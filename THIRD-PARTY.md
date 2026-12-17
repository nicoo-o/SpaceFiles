# Composants tiers de SpaceFiles

SpaceFiles (licence MIT, voir `LICENSE`) embarque ou lie les composants ci-dessous. Toutes les licences sont permissives.
Les dépendances sont celles de `Cargo.lock` (relevé avec `cargo deny list`, outil cargo-deny 0.22.2, le 28/11/2026) ;
la politique de licences est dans `deny.toml`.

Quand une dépendance est sous double licence (« MIT OU Apache-2.0 »), SpaceFiles l'utilise sous la licence MIT.

## Dépendances Rust directes

| Crate | Version | Licence |
|---|---|---|
| regex | 1.13.1 | MIT OU Apache-2.0 |
| vte | 0.15.0 | MIT OU Apache-2.0 |
| webview2-com | 0.34.0 | MIT |
| windows | 0.58.0 | MIT OU Apache-2.0 |
| windows-core | 0.58.0 | MIT OU Apache-2.0 |

## Dépendances Rust transitives

| Crate | Version | Licence |
|---|---|---|
| arrayvec | 0.7.8 | MIT OU Apache-2.0 |
| memchr | 2.8.3 | MIT OU Unlicense |
| proc-macro2 | 1.0.107 | MIT OU Apache-2.0 |
| quote | 1.0.47 | MIT OU Apache-2.0 |
| regex-automata | 0.4.18 | MIT OU Apache-2.0 |
| regex-syntax | 0.8.11 | MIT OU Apache-2.0 |
| syn | 2.0.119 | MIT OU Apache-2.0 |
| thiserror | 1.0.69 | MIT OU Apache-2.0 |
| thiserror-impl | 1.0.69 | MIT OU Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OU Apache-2.0) ET Unicode-3.0 |
| webview2-com-macros | 0.8.1 | MIT |
| webview2-com-sys | 0.34.0 | MIT |
| windows-implement | 0.58.0 | MIT OU Apache-2.0 |
| windows-interface | 0.58.0 | MIT OU Apache-2.0 |
| windows-result | 0.2.0 | MIT OU Apache-2.0 |
| windows-strings | 0.1.0 | MIT OU Apache-2.0 |
| windows-targets | 0.52.6 | MIT OU Apache-2.0 |
| windows_aarch64_gnullvm | 0.52.6 | MIT OU Apache-2.0 |
| windows_aarch64_msvc | 0.52.6 | MIT OU Apache-2.0 |
| windows_i686_gnu | 0.52.6 | MIT OU Apache-2.0 |
| windows_i686_gnullvm | 0.52.6 | MIT OU Apache-2.0 |
| windows_i686_msvc | 0.52.6 | MIT OU Apache-2.0 |
| windows_x86_64_gnu | 0.52.6 | MIT OU Apache-2.0 |
| windows_x86_64_gnullvm | 0.52.6 | MIT OU Apache-2.0 |
| windows_x86_64_msvc | 0.52.6 | MIT OU Apache-2.0 |

Plusieurs de ces crates (macros, `windows_*` d'autres architectures) ne sont pas liées à l'exécutable pour la cible
Windows x86-64 ; elles figurent ici parce qu'elles sont dans `Cargo.lock`.

## Polices embarquées

Les deux polices sont incluses dans l'exécutable (`include_bytes!`) et distribuées sous la licence SIL Open Font
License, version 1.1 (https://openfontlicense.org). Le texte complet de chaque licence est livré avec l'application, dans
le dossier d'installation, et dans le dépôt sous `assets/fonts/`.

| Police | Auteurs | Fichier source | Texte de la licence |
|---|---|---|---|
| Doto | Copyright 2024 The Doto Project Authors | `assets/fonts/Doto.ttf` | `assets/fonts/OFL-Doto.txt` (installé : `OFL-Doto.txt`) |
| JetBrains Mono | Copyright 2020 The JetBrains Mono Project Authors | `assets/fonts/JetBrainsMono-Regular.ttf` | `assets/fonts/OFL.txt` (installé : `OFL-JetBrainsMono.txt`) |

## Composants du système

SpaceFiles utilise des API de Windows (Win32, Direct2D, DirectWrite, WebView2 Runtime pour le coup d'œil HTML). Ils ne
sont pas redistribués avec l'application.
