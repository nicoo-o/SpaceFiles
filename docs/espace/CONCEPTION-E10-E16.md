# Conceptions à valider : E10 (administrateur) et E16 (alerte SpaceNotch)

État au 23/11/2026 : **rien de ce document n'est codé.** Ces deux étapes touchent la sécurité (élévation) et un contrat
entre deux dépôts ; le plan (§ 6 de `PLAN-ESPACE.md`, décision 7) exige la validation écrite de l'auteur avant le code.
Ce document propose, l'auteur tranche.

## E10 : processus élevé à la demande

**Principe.** SpaceFiles et son résident ne sont jamais élevés. Une action qui demande l'administrateur lance un **second
processus** (`spacefiles.exe --admin <action>`) par `ShellExecuteExW` avec le verbe `runas` : Windows affiche l'UAC **à chaque
fois**, rien n'est mémorisé. Refus de l'UAC = erreur `ERROR_CANCELLED` (1223), dite à l'écran, aucune action.

**Actions permises (liste fermée, une valeur d'énumération, jamais une ligne de commande libre)** :
1. `taille-hibernation` : lit `hiberfil.sys` (lecture seule).
2. `composants-windows` : lit la taille avec `DISM /Online /Cleanup-Image /AnalyzeComponentStore`, puis, après confirmation à
   l'écran, `DISM /Online /Cleanup-Image /StartComponentCleanup` (outil de Windows, jamais de suppression dans `WinSxS`).
3. `points-restauration` : taille lue par `vssadmin list shadowstorage` (lecture seule) ; réduction en gardant le plus récent
   seulement après confirmation.
4. `onedrive-liberer` : retire l'état « local » d'un dossier OneDrive (`attrib +U -P`), réversible.

**Garde-fous.**
- Le processus élevé **valide lui-même** l'action reçue (liste fermée) ; il ignore tout argument inconnu et sort (code 2).
- Il appelle les exécutables de Windows par **chemin absolu** (`%SystemRoot%\System32\dism.exe`), jamais par le `PATH`.
- Résultat rendu par un **tube nommé** que le parent crée (nom `spacefiles-admin-<hex>` passé en argument et validé, DACL Administrateurs + SYSTEM, client ouvert en niveau d'identification). Le processus élevé n'écrit jamais dans le profil (relecture du 23/11/2026 : un dossier modifiable par l'utilisateur, écrit en administrateur, est détournable). La page borne la lecture à 64 Ko et ignore tout champ inconnu.
- Chiffres **avant / après** lus et affichés ; un échec de DISM est montré avec son code, pas masqué.
- Aucune élévation depuis le résident ni depuis une minuterie : seulement après un geste explicite sur la page.

**Questions pour l'auteur.**
- A. Accepter un second lancement de `spacefiles.exe` en élevé (même binaire, argument `--admin`) ? Alternative : un petit
  `spacefiles-admin.exe` séparé (+ taille sur disque, surface plus petite).
- B. La réduction des points de restauration (3) est-elle voulue, ou lecture seule suffit-elle ? **Levée le 23/11/2026 : voulue, plafond 5 Go (page OUTILS).**
- C. Le nettoyage des composants Windows (2) : avec ou sans l'option `/ResetBase` ? (Proposition : **sans**, car elle
  empêche de désinstaller les mises à jour.)

## E16 : alerte « disque presque plein » dans SpaceNotch

**Proposition de contrat** (à ajouter à `docs/ecosystem/protocol.md` seulement après accord ; **non encore ajoutée**) :

Événement de SpaceFiles vers SpaceNotch, même mécanique que `terminal.done` : `kind:"event"`, `name:"disk.low"`,
`args: {"drive":"C:","usedPercent":92,"reclaimableBytes":15032385536}`.
- `drive` : lettre suivie de `:`, 2 caractères ; `usedPercent` : entier 0–100 ; `reclaimableBytes` : entier ≥ 0, ou
  absent si NETTOYAGE n'a pas mesuré.
- **Déclenchement** : au plus une fois par lecteur et par jour, seulement quand le lecteur dépasse le seuil du réglage
  `disque_alerte_pourcent` (proposition : 90, 0 = jamais), et rendu de nouveau possible quand il repasse sous le seuil.
- `reclaimableBytes` vient de la dernière mesure de NETTOYAGE (jamais de parcours déclenché pour l'alerte).
- Aucun chemin, aucun nom de fichier ; SpaceNotch affiche « C: 92 % plein, 14 Go récupérables » et ignore les champs inconnus,
  borne `usedPercent`, jette un événement mal formé.
- Capacité annoncée dans le `hello` de SpaceFiles : `disk.low` (le `hello` de SpaceNotch ne change pas : il reçoit).

**Questions pour l'auteur.**
- D. Seuil par défaut 90 % ? Une alerte par jour suffit-elle ?
- E. SpaceNotch ouvre-t-il ESPACE (`spacefiles://espace`) au clic sur l'alerte ? (Demande un point d'entrée côté SpaceFiles :
  non existant aujourd'hui.)

Côté code après accord : `src/eco/` (émission, test de forme de l'événement) et, dans l'autre dépôt
(`..\dynamic iland windows`), la réception et l'affichage ; les deux dépôts changent ensemble.
