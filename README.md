<p align="right"><b>English</b> · <a href="README.fr.md">Français</a></p>

<p align="center">
  <img src="docs/readme/titre.svg" alt="SpaceFiles, drawn in dots" width="854">
</p>

<h3 align="center">The file explorer for Windows 11 that you can read at a glance.</h3>

<p align="center">
  Dual pane. Command palette. Real undo. Disk cleanup. Dot-matrix look.<br>
  <sub>Rust, raw Win32, Direct2D · no UI framework · no telemetry · free and open source</sub>
</p>

<p align="center">
  <a href="https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe"><img src="https://img.shields.io/badge/%E2%AC%87%20DOWNLOAD%20FOR%20WINDOWS%2011-Setup.exe-111111?style=for-the-badge&labelColor=d71921" alt="Download SpaceFiles-Setup.exe" height="44"></a>
</p>

<p align="center">
  <sub><a href="https://github.com/nicoo-o/SpaceFiles/releases/latest">All files, portable zip, checksums</a></sub>
</p>

<p align="center">
  <img src="https://img.shields.io/github/v/release/nicoo-o/SpaceFiles?style=flat-square&color=111111&label=version" alt="Latest version">
  <img src="https://img.shields.io/badge/Windows-11-555555?style=flat-square" alt="Windows 11">
  <img src="https://img.shields.io/badge/Rust-2021-b7410e?style=flat-square&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/telemetry-none-2ea043?style=flat-square" alt="No telemetry">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-555555?style=flat-square" alt="MIT"></a>
</p>

<p align="center">
  <img src="docs/readme/demo.gif" alt="Tour: list, grid, dual pane, command palette, quick look" width="880"><br>
  <sub>The real app, on a demo folder: list, grid, dual pane, command palette (<kbd>Ctrl</kbd>+<kbd>K</kbd>), quick look (<kbd>Space</kbd>). Recorded on v0.1.0.</sub>
</p>

---

## Install in three steps

1. **Download** [`SpaceFiles-Setup.exe`](https://github.com/nicoo-o/SpaceFiles/releases/latest/download/SpaceFiles-Setup.exe).
2. **Double-click it.** Windows will say *"Windows protected your PC"* because the app is not signed: click **More info**, then **Run anyway**. ([Why, and how to check the file](#can-i-trust-it))
3. **Click Next.** SpaceFiles is in your Start menu. When a new version is out, it asks you before downloading anything.

> No install? Take `SpaceFiles-v…-portable.zip` from the [releases](https://github.com/nicoo-o/SpaceFiles/releases/latest), unzip it, run `spacefiles.exe`.
>
> The interface is in **French**.

## What you get

<table>
<tr>
<td width="33%" valign="top">

**🪟 Dual pane**<br>
<kbd>F6</kbd> splits the window. Compare two folders, sync them, copy the differences as Markdown.

</td>
<td width="33%" valign="top">

**⌨️ Command palette**<br>
<kbd>Ctrl</kbd>+<kbd>K</kbd> and type. Every command, one keystroke away.

</td>
<td width="33%" valign="top">

**👁 Quick look**<br>
<kbd>Space</kbd> on a file shows it: images, documents, code, media. On a folder it computes the size.

</td>
</tr>
<tr>
<td valign="top">

**↩️ Real undo**<br>
Copy, move and recycle go through Windows' own `IFileOperation`: <kbd>Ctrl</kbd>+<kbd>Z</kbd> / <kbd>Ctrl</kbd>+<kbd>Y</kbd>. Queue with pause and resume.

</td>
<td valign="top">

**🔎 Fast search**<br>
Type to filter, <kbd>Ctrl</kbd>+<kbd>F</kbd> to search below. Home-made index with filters: `ext:` `taille>` `modif:` `contenu:`.

</td>
<td valign="top">

**💽 Where did my space go?**<br>
Folders by size, a treemap, safe cleanup, installed programs, startup apps, memory. Nothing is deleted without asking.

</td>
</tr>
<tr>
<td valign="top">

**💻 Built-in terminal**<br>
A shell in the same window, in the folder you are looking at, with <kbd>Tab</kbd> completion.

</td>
<td valign="top">

**🧰 File chores**<br>
Batch rename with regular expressions, duplicate finder, archives, SHA-256, tags and pins.

</td>
<td valign="top">

**🎨 Three views, two themes**<br>
List, grid, Miller columns. Dark, light or auto. Reduced motion switches every animation off.

</td>
</tr>
</table>

## See it

<table>
<tr><td width="50%"><img src="docs/readme/vitrine-sombre-liste.png" alt="List view, dark" width="100%"></td><td width="50%"><img src="docs/readme/vitrine-sombre-grille.png" alt="Grid view, dark" width="100%"></td></tr>
<tr><td width="50%"><img src="docs/readme/vitrine-sombre-double.png" alt="Dual pane, dark" width="100%"></td><td width="50%"><img src="docs/readme/vitrine-sombre-palette.png" alt="Command palette, dark" width="100%"></td></tr>
</table>

<details>
<summary><b>The light theme</b></summary>
<br>
<table>
<tr><td width="50%"><img src="docs/readme/vitrine-clair-liste.png" alt="List view, light" width="100%"></td><td width="50%"><img src="docs/readme/vitrine-clair-grille.png" alt="Grid view, light" width="100%"></td></tr>
<tr><td width="50%"><img src="docs/readme/vitrine-clair-double.png" alt="Dual pane, light" width="100%"></td><td width="50%"><img src="docs/readme/vitrine-clair-apercu.png" alt="Quick look on an image, light" width="100%"></td></tr>
</table>
</details>

## The keys worth knowing

| Keys | Does |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>K</kbd> | Command palette: if you remember one, remember this one |
| <kbd>Space</kbd> | Quick look |
| <kbd>F6</kbd> | Dual pane |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> | Type a path |
| <kbd>Ctrl</kbd>+<kbd>T</kbd> | New tab |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> | Undo a copy, a move, a deletion to the bin |
| <kbd>Win</kbd>+<kbd>E</kbd> | Open SpaceFiles (once you enable it in the settings) |

## Versus File Explorer

Not a verdict: a list of what differs. Windows' own File Explorer is better integrated with the shell and the cloud.

| | File Explorer (Windows 11) | SpaceFiles |
|---|---|---|
| Dual pane | no | **yes**, with folder comparison |
| Miller columns | no | **yes** |
| Command palette | no | **yes** |
| Built-in terminal | no (opens another app) | **yes** |
| Disk usage map | no | **yes** |
| Language | your system language | French only |
| Signed by Microsoft | **yes** | no |

## Can I trust it?

You are asked to run a program from a stranger. Here is what is true, and how to check it yourself.

<details>
<summary><b>Open the checklist</b></summary>

- **Windows will warn you.** There is no code-signing certificate (it costs money; see
  [`docs/release/signature-et-mises-a-jour.md`](docs/release/signature-et-mises-a-jour.md)). Smart App Control, if
  enabled, may refuse the file outright; that is Windows' rule, not something to bypass here.
- **It is built in the open.** The files in a release are compiled by GitHub from this source code, by
  [this workflow](.github/workflows/release.yml). You can read its log in the *Actions* tab.
- **Check the file.** Each release carries `SHA256SUMS.txt`. In PowerShell,
  `Get-FileHash .\SpaceFiles-Setup.exe -Algorithm SHA256` must print the hash listed there.
- **No telemetry, no account.** The installed version asks GitHub once a day whether a new version is out (there is a
  button to stop that); the portable zip does not.
- **What it writes.** Settings and caches go to `%APPDATA%\SpaceFiles` and `%LOCALAPPDATA%\SpaceFiles`; the installer
  adds a shortcut, a startup entry and an uninstall entry. Details in [`docs/installation.md`](docs/installation.md).
- **Uninstall** from Windows settings like any app. Your data is kept unless you ask otherwise.

</details>

## By the numbers

| What | Value |
|---|---|
| The whole app | one executable of about **6 MB** (6,187,520 bytes on the author's build, 17 December 2026) |
| The installer | about **4 MB** |
| Automated tests | **2,048** (`cargo test` on the author's PC, December 2026) |
| Folder of 200,000 entries | listed in **0.9 s** (one single measurement, November 2026) |
| Index of 2.5 million items | about 4 min 30 s, 110 MB (November 2026) |

## Part of the Space suite

- **SpaceFiles**: your files. You are here.
- [**SpaceNotch**](https://github.com/nicoo-o/SpaceNotch): the Dynamic Island for Windows 11.
- [**SpaceHub**](https://github.com/nicoo-o/SpaceHub): the meeting point of the suite.

They talk through named pipes restricted to your user account, and none of them needs the others
([protocol](docs/ecosystem/protocol.md)).

## Build it yourself

Windows 11 and a Rust toolchain.

```powershell
cargo build --release                        # target\release\spacefiles.exe
cargo test                                   # the tests
./tools/installeur/construire.ps1            # dist\SpaceFiles-Setup-<version>.exe (needs Inno Setup 6.7)
```

## Known limits

- Not signed, so SmartScreen warns. Tested on Windows 11 only.
- French only: interface, comments and documentation.
- SFTP, WebDAV, NAS backup and MTP are behind an `experimental` setting, off by default.
- WebView2 is used for one thing only, the HTML preview, and is optional.
- Automated tests do not cover what needs a real mouse, a second screen or full screen.
- History and older limits: [`CHANGELOG.md`](CHANGELOG.md).

## About

Built by one person, with a lot of help from coding agents; [`AGENTS.md`](AGENTS.md) is the rulebook they follow,
and a decent tour of the code for humans too. [MIT](LICENSE). The fonts in `assets/fonts` keep their own licences.

<p align="center"><sub>If this is your kind of tool, a ⭐ helps others find it.</sub></p>
