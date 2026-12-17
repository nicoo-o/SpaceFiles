<p align="right"><b>English</b> · <a href="README.fr.md">Français</a></p>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/titre-tel-en.svg">
  <img src="docs/readme/v3/titre-en.svg" alt="SpaceFiles. The file explorer Windows should have had." width="100%">
</picture>

<p align="center">
  <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe"><img src="docs/readme/v3/bouton-en.svg" alt="Download SpaceFiles for Windows 11, free" width="420"></a>
</p>

<p align="center">
  <sub>Windows 11 · 4 MB · open source · no account · no ads · interface in French for now · <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest">portable version</a></sub>
</p>

<img src="docs/readme/v3/film.webp" alt="SpaceFiles in action: photo quick look, search, dual pane, disk map" width="100%">

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/section-double-tel-en.svg">
  <img src="docs/readme/v3/section-double-en.svg" alt="F6. Two folders, side by side." width="100%">
</picture>

<img src="docs/readme/v3/double-panneau.webp" alt="F6 opens a second pane, four photos go from one folder to the other with F5" width="100%">

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/section-recherche-tel-en.svg">
  <img src="docs/readme/v3/section-recherche-en.svg" alt="Ctrl+K. Type a few letters, it's found." width="100%">
</picture>

<img src="docs/readme/v3/recherche.webp" alt="Ctrl+K, type a folder name, Enter: the folder is open" width="100%">

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/section-apercu-tel-en.svg">
  <img src="docs/readme/v3/section-apercu-en.svg" alt="Space. Look without opening." width="100%">
</picture>

<img src="docs/readme/v3/apercu.webp" alt="Space shows a photo full size, the arrow keys move to the next one" width="100%">

<p align="center">And when you need a terminal, it opens in the right folder already: <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>T</kbd></p>

<img src="docs/readme/v3/terminal.webp" alt="Ctrl+Alt+T opens a terminal under the file list, in the current folder" width="100%">

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/section-place-tel-en.svg">
  <img src="docs/readme/v3/section-place-en.svg" alt="What is filling up my PC?" width="100%">
</picture>

<img src="docs/readme/v3/carte-du-disque.webp" alt="The disk map: go into Videos, then see file types and the biggest files" width="100%">

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/grille-tel-en.svg">
  <img src="docs/readme/v3/grille-en.svg" alt="Also: Ctrl+Z, tabs, a 4 MB installer, dark or light theme, no ads, account or tracking, duplicate finder, batch rename." width="100%">
</picture>

<br><br>

<picture>
  <source media="(max-width: 600px)" srcset="docs/readme/v3/etapes-tel-en.svg">
  <img src="docs/readme/v3/etapes-en.svg" alt="Ready in 30 seconds: download, double-click, it's yours." width="100%">
</picture>

<p align="center">
  <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe"><img src="docs/readme/v3/bouton-en.svg" alt="Download SpaceFiles for Windows 11, free" width="420"></a>
</p>

<br>

### You might be wondering

<details>
<summary><b>Windows shows a warning, is that normal?</b></summary>
<br>

Yes: the app is not signed. Click **More info**, then **Run anyway**. (If Smart App Control is on, Windows may refuse the file.)

The files in each release are compiled by GitHub from this code, by [this workflow](.github/workflows/release.yml), and their hashes are in `SHA256SUMS.txt`.

</details>

<details>
<summary><b>Does it touch my files?</b></summary>
<br>

Only when you ask it to. Copies, moves and deletes go through Windows' own engine, with the Recycle Bin and <kbd>Ctrl</kbd>+<kbd>Z</kbd>.

</details>

<details>
<summary><b>What about my data?</b></summary>
<br>

It stays on your PC. No account, no telemetry. Settings and caches live in `%APPDATA%\SpaceFiles` and `%LOCALAPPDATA%\SpaceFiles`. The installed version asks GitHub once a day whether an update exists (one button turns that off).

</details>

<details>
<summary><b>And if I want to uninstall it?</b></summary>
<br>

Windows Settings → Apps → SpaceFiles → Uninstall. Your data is kept unless you ask otherwise. Details: [`docs/installation.md`](docs/installation.md).

</details>

<br>

### For the curious

<details>
<summary><b>Everything else it does</b></summary>
<br>

- Operation queue with pause and resume
- List, grid or Miller columns
- Tabs (<kbd>Ctrl</kbd>+<kbd>T</kbd>), type a path (<kbd>Ctrl</kbd>+<kbd>L</kbd>), open with <kbd>Win</kbd>+<kbd>E</kbd>
- Search with filters: `ext:` `taille>` `modif:` `contenu:`
- Folder comparison and sync
- Archives, SHA-256, tags
- Cleanup, installed programs, startup apps, memory
- Works with [SpaceNotch](https://github.com/nicoo-o/SpaceNotch) and [SpaceHub](https://github.com/nicoo-o/SpaceHub)

</details>

<details>
<summary><b>By the numbers</b></summary>
<br>

| What | Value |
|---|---|
| The whole app | one executable of about **6 MB** (6,201,856 bytes, 17 December 2026) |
| The installer | about **4 MB** |
| Automated tests | **2,048** (December 2026) |
| Folder of 200,000 entries | listed in **0.9 s** (one single measurement, November 2026) |
| Index of 2.5 million items | about 4 min 30 s, 110 MB (November 2026) |

</details>

<details>
<summary><b>Build it yourself</b></summary>
<br>

Rust, raw Win32, Direct2D, no UI framework. You need Windows 11 and a Rust toolchain.

```powershell
cargo build --release                        # target\release\spacefiles.exe
cargo test                                   # the tests
./tools/installeur/construire.ps1            # dist\SpaceFiles-Setup-<version>.exe (needs Inno Setup 6.7)
```

Tour of the code: [`AGENTS.md`](AGENTS.md). History: [`CHANGELOG.md`](CHANGELOG.md).

</details>

<br>

<p align="center"><sub><a href="LICENSE">MIT</a> · Rust · Space suite: SpaceFiles · <a href="https://github.com/nicoo-o/SpaceNotch">SpaceNotch</a> · <a href="https://github.com/nicoo-o/SpaceHub">SpaceHub</a></sub></p>
