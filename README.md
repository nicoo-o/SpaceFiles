<p align="right"><b>English</b> · <a href="README.fr.md">Français</a></p>

<p align="center">
  <img src="docs/readme/v2-banniere-en.png" alt="SpaceFiles. Fast. Dark. Precise. The app window, on a demo folder." width="100%">
</p>

<p align="center">
  <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe"><img src="docs/readme/v2-bouton-en.png" alt="Download SpaceFiles for Windows 11" width="460"></a>
</p>

<p align="center">
  <sub>Free · open source · no telemetry · interface in French · <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest">portable version</a></sub>
</p>

<br>

<img src="docs/readme/v2-titre-en-01.png" alt="01 Dual pane (F6)" width="100%">

Two folders side by side in one window. <kbd>F6</kbd> to open, <kbd>Tab</kbd> to switch between them.

<img src="docs/readme/v2-double.png" alt="Dual pane: Projets on the left, Voyage-Islande on the right" width="100%">

<br>

<img src="docs/readme/v2-titre-en-02.png" alt="02 Command palette (Ctrl+K)" width="100%">

A file, a folder or a command: <kbd>Ctrl</kbd>+<kbd>K</kbd>, type, <kbd>Enter</kbd>.

<img src="docs/readme/v2-palette.png" alt="The command palette open over the Projets folder" width="100%">

<br>

<img src="docs/readme/v2-titre-en-03.png" alt="03 Where did my space go" width="100%">

Your whole disk as a map: the biggest rectangle is what weighs the most. Cleanup is right next to it, and nothing goes without asking you.

<img src="docs/readme/v2-place.png" alt="The disk map in PC Health, on demo data" width="100%">

<br>

<img src="docs/readme/v2-titre-en-04.png" alt="04 Quick look (Space) and terminal" width="100%">

<kbd>Space</kbd> shows a file without opening it. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>T</kbd> opens a terminal in the folder you are looking at.

<img src="docs/readme/v2-coup-oeil-terminal.png" alt="Quick look on an image, and the built-in terminal open under the file list" width="100%">

<br>

<img src="docs/readme/v2-titre-en-05.png" alt="05 Everything else" width="100%">

<details>
<summary><b>What else it does</b></summary>
<br>

- Undo a copy, a move or a delete to the bin: <kbd>Ctrl</kbd>+<kbd>Z</kbd>
- Operation queue with pause and resume
- List, grid or Miller columns; dark, light or automatic theme
- Tabs (<kbd>Ctrl</kbd>+<kbd>T</kbd>), type a path (<kbd>Ctrl</kbd>+<kbd>L</kbd>), open with <kbd>Win</kbd>+<kbd>E</kbd>
- Search with filters: `ext:` `taille>` `modif:` `contenu:`
- Folder comparison and sync
- Batch rename, duplicates, archives, SHA-256, tags
- Installed programs, startup apps, memory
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

<img src="docs/readme/v2-titre-en-06.png" alt="06 Questions" width="100%">

<details>
<summary><b>Windows shows a warning?</b></summary>
<br>

That is expected: the app is not signed. Click **More info**, then **Run anyway**. (If Smart App Control is on, Windows may refuse the file.)

The files in each release are compiled by GitHub from this code, by [this workflow](.github/workflows/release.yml), and their hashes are in `SHA256SUMS.txt`.

</details>

<details>
<summary><b>What about my data?</b></summary>
<br>

It stays on your PC. No account, no telemetry. Settings and caches live in `%APPDATA%\SpaceFiles` and `%LOCALAPPDATA%\SpaceFiles`. The installed version asks GitHub once a day whether an update exists (one button turns that off).

</details>

<details>
<summary><b>How do I uninstall it?</b></summary>
<br>

Windows Settings → Apps → SpaceFiles → Uninstall. Your data is kept unless you ask otherwise. Details: [`docs/installation.md`](docs/installation.md).

</details>

<br>

<p align="center">
  <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe"><img src="docs/readme/v2-bouton-en.png" alt="Download SpaceFiles for Windows 11" width="460"></a>
</p>

<p align="center"><sub><a href="LICENSE">MIT</a> · Rust · Space suite: SpaceFiles · <a href="https://github.com/nicoo-o/SpaceNotch">SpaceNotch</a> · <a href="https://github.com/nicoo-o/SpaceHub">SpaceHub</a></sub></p>
