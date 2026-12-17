# Suite des audits : ordre, cycles et garde-fous (27/11/2026)

Décisions de l'auteur du 27/11 : un cycle complet par lot ; les 12 audits QD (recherches web comprises) ; captures
au clavier avec `/snapshot` (lues par `regard`) ; installation de `cargo-deny` et `cargo-audit` (accord redemandé au
moment de chaque installation). Catalogue d'origine : `docs/PLAN-SANTE-PC.md` § 4 decies et undecies.

## Cycle d'un lot (le même à chaque fois)

1. **Audit** en lecture seule ou en essai sous `%TEMP%` : rapport `docs/audit/<lot>-2026-11-27.md`, chaque constat
   marqué REPRODUIT ou PAR LECTURE avec `fichier:ligne`, section « Toujours non audité » honnête.
2. **Correction** : importants d'abord, mineurs ensuite, par l'agent `implementeur` ; `rust-reviewer` après tout
   changement Win32, COM ou `unsafe`. Un point qui demande un choix de conception : question à l'auteur, pas de choix seul.
3. **Deuxième passe** : relecture indépendante des corrections (rapport `reverification-*.md`), `cargo build --release`
   et `cargo test --release` relus par moi, nombre de tests qui ne baisse pas.
4. **Clôture** (règle n° 5 d'`AGENTS.md`) : commit local, `installer.ps1`, état dans `PLAN-SANTE-PC.md`, liste des
   vérifications manuelles de l'auteur. Aucun push.

## Ordre des lots

| Lot | Audits | Pourquoi à cette place |
|---|---|---|
| **S1** Clôture des zones lues à moitié | Lacunes des rapports existants : `minuteries/mod.rs`, `terminal/restauration.rs`, `migration.rs`, reprise d'une copie après plantage, fuites mémoire/handles mesurées dans le temps (QF3/QF5) | Des fichiers dits « non lus » : à finir avant d'ouvrir du neuf |
| **S2** Win32 et données | QWC1 à QWC6 (COM, fenêtres, messages, ressources, Shell, notifications), QDA (cohérence index/fichiers/réglages), QOB (journaux sans données personnelles) | Plus fort risque (`panic = abort`) ; `rust-reviewer` systématique |
| **S3** Compatibilité et formats | QC2 (noms, Unicode), QC3 (dates, unités), QC4 (presse-papiers, glisser-déposer), QC5 (associations, `.lnk`), QLO (langue), QA2 (réglages, migration) | Essais sous `%TEMP%` avec le jeu de noms piégés QP3 |
| **S4** Écosystème et système | QA1 (contrat Eco, **deux dépôts : plan commun avec l'auteur avant tout code**), QIN (intégration Windows), QC6 (session Windows), QC7 (environnements restreints) | Touche SpaceNotch et le Hub : lecture seule hors de ce dépôt |
| **S5** Build, distribution, licences | QA4 (build reproductible, deux compilations, empreinte SHA-256), QA5 (mise à jour, SmartScreen), QA6 (licences, Doto, ffmpeg) + `cargo deny check` et `cargo audit` | Outils à installer : accord demandé juste avant |
| **S6** Rendu | QVR1 à QVR7, QD5 (animations), QD6 (hiérarchie, états vides), QD9 (maquette v6) | Captures au clavier ; le survol et la souris vont dans la liste de l'auteur |
| **S7** Design et textes | QD4 (jetons), QD7 (ton, glossaire), QD10 (messages d'erreur), QD11 (clavier, contraste), QD12 (premier lancement, désinstallation), QD1 (identité), QD8 (cohérence entre apps, lecture seule) | Mesurable dans le code d'abord |
| **S8** Positionnement | QD2 (comparaison Explorateur 11, Files, Directory Opus, Total Commander, Xplorer²), QD3 (tendances) avec recherches web | Subjectif ; **rien n'est adopté sans accord** : trois listes (adopter, refuser, étudier) |
| **S9** Architecture | QA3 (dette, modules, 5 refontes classées), QC1 et QC8 (matrice de compatibilité, matériel : seuils écrits) | À la fin : s'appuie sur tout ce qui précède |

Chantiers à part, décidés après les audits : **QUI6-a** (UI Automation, gros chantier d'accessibilité) et les refontes
classées par QA3. Chacun reçoit son plan en quelques lignes validé avant le code.

## Garde-fous

- Hors de ma portée, listés dans le rapport du lot concerné et laissés à l'auteur : disque plein, coupure réseau,
  ReFS, BitLocker, DPI réel, matériel varié, survol et tout ce qui exige la souris.
- Jamais de clic ni de déplacement de souris simulé ; essais réels sous `%TEMP%` ou faux profil (`APPDATA` et
  `LOCALAPPDATA` redirigés, `SPACEFILES_SANS_REGISTRE=1`) ; données des apps jamais modifiées.
- Un sous-agent à la fois (un lot ne touche pas les fichiers d'un autre) ; fichiers `.rs` en LF (`archive.rs` en CRLF :
  ne pas y toucher).
- Après chaque lot : proposer `/clear` si la session est longue, l'état durable étant dans ce fichier et dans
  `PLAN-SANTE-PC.md`.

## Suivi (à cocher à chaque clôture)

- [x] ZR-08 et ZR-06 (commit eace8a4)
- [x] S1 (27/11 : 2 importants corrigés, 20 mineurs laissés en attente de choix)  - [x] S2 (28/11 : audit `docs/audit/s2-win32-et-donnees-2026-11-27.md`, corrections + relecture Win32 ; reste S2-07 et S2-08 à trancher)  - [x] S3 (28/11 : commit 0f94925, rapport `docs/audit/s3-compatibilite-et-formats-2026-11-28.md` ; S3-02 reporté, S3-05, S3-08, S3-11 non touchés ; ShellExecuteW avec `\\?\` à essayer par l'auteur)  - [x] S4 (28/11 : audit `docs/audit/s4-ecosysteme-et-systeme-2026-11-28.md`, QIN-01, QC6-01, QIN-02, QIN-03 (1re moitié), QIN-04, QIN-05, QC7-02 corrigés ; QA1 : décisions écrites dans protocol.md, code à faire des deux côtés ; QC6-02, QC6-03, QC7-01, QC7-03 faits dans le lot S4 bis ; plan QA1 dans docs/ecosystem/plan-qa1.md)  - [x] S5 (28/11 : rapport `docs/audit/s5-build-distribution-licences-2026-11-28.md` ; manifeste longPathAware en GNU, build reproductible (`.cargo/config.toml`), `deny.toml`, `THIRD-PARTY.md` ; corbeille refusée pour un chemin de 260 caractères ou plus ; QA5 et ffmpeg : rien à corriger, décisions de l'auteur)  - [x] S6 (28/11 : rapport `docs/audit/s6-rendu-2026-11-28.md`, lecture seule ; S6-01, S6-02, S6-03, S6-10, S6-15 corrigés, relecture Win32 ; lot 2 le 28/11 (commit dbbbf46) ; S6-04 et S6-06 (commit 53cdd52) ; lot 3 le 28/11 : S6-16 Miller, 18, 20, 22 et 26 à 28 (écarts assumés dans le cadrage), 23, 29, 30, M4, M6, M7, 12 constats de relecture ; S6-05 et S6-11 décidés (non justifiés à 60 Hz, 240 Hz à essayer par l'auteur) ; reste tout ce qui exige l'œil)  - [x] S7 (28/11 : commit f338b97, rapport `docs/audit/s7-design-et-textes-2026-11-28.md` ; jetons, accents des capitales, messages d'erreur court + action, Échap des modales, clé Uninstall HKCU et désinstalleur, 1622 tests ; restes : espacement migré en partie, Contraste élevé et rendu des accents non vus à l'écran)  - [x] S8 (28/11 : rapport `docs/audit/s8-positionnement-2026-11-28.md`, recherches web ; trois listes adopter / étudier / refuser proposées, rien adopté ; xplorer² non établi)  - [x] S9 (28/11 : rapport `docs/audit/s9-architecture-2026-11-28.md` ; 8 `unwrap` de production supprimés (1623 tests) ; exe 5,54 Mo > 5,5 Mo : budget relevé à 5,7 Mo, à confirmer ; refonte `procedure.rs` retenue, plan court à valider avant le code ; budgets de démarrage et de mémoire non remesurés)
