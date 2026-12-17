# Refonte de `src/fenetre/procedure.rs` : plan court (28/11/2026), à valider avant tout code

**But** : `procedure.rs` fait 2 781 lignes avec un seul `match msg` de ~55 bras (WM_KEYDOWN : 540 lignes, WM_LBUTTONDOWN :
270, WM_LBUTTONUP : 220, WM_PAINT : 225, WM_MOUSEMOVE : 175). On déplace les corps de bras vers des fichiers par famille.
**Aucun changement de comportement** : déplacement pur, pas de « nettoyage » au passage.

## Méthode

Chaque bras long devient `unsafe fn bras_<nom>(hwnd, msg, wparam, lparam) -> LRESULT` dans `src/fenetre/messages/<famille>.rs`.
Le `match` garde une ligne par bras : `WM_X => messages::souris::bras_x(hwnd, msg, wparam, lparam),`. `msg` est passé parce
que certains bras finissent par `DefWindowProcW(hwnd, msg, …)`. Les `return LRESULT(..)` internes restent valables dans la
fonction extraite. Les gardes (`WM_NCCALCSIZE if …`, `WM_CLOSE if …`, `WM_SETCURSOR if …`) restent dans le `match`, car
leur ordre décide du bras choisi. `retenir_si_modale` reste en tête de procédure, intact.

## Familles et ordre (un lot = une famille, du moins risqué au plus risqué)

| Lot | Famille | Bras (lignes actuelles) | Risque |
|---|---|---|---|
| 1 | Messages internes postés | WM_LECTURE, GIT, FOND, OUTIL, SAUVEGARDE, PALETTE_*, VIGNETTE, GALERIE, PROGRES, OPERATION_FINIE, STOCKAGE, TERMINAL, APERCU, CHANGEMENT (65-560) | Faible : pas d'entrée utilisateur |
| 2 | Système et session | **Fait le 30/11** (16 bras, `messages/systeme.rs`) : DEVICECHANGE, LACHER_DISQUE, WTSSESSION_CHANGE, SESSION_CHANGEE, POWERBROADCAST, DISQUES, NETTOYAGE_PROGRES, QUERYENDSESSION, ENDSESSION, DISPLAYCHANGE, SETTINGCHANGE, COPYDATA, ONGLETS_COPIES, OUVRIR_ICI, HOTE_FOCUS, UIA_ACTION ; WM_IMAGE_ANIMATION reste (une ligne). WM_UIA_ACTION est parti ici (reste séparé de GETOBJECT, lot 3). Lot 1 fait le 30/11 aussi (25 bras, `postes.rs`). | Moyen : veille et fermeture |
| 3 | Fenêtre et DPI | **Fait le 30/11** (8 bras, `messages/fenetre.rs`) : NCCREATE, NCHITTEST, SIZE, DPICHANGED, ACTIVATE, APPARENCE, GETOBJECT, DESTROY. NCCALCSIZE et les trois CLOSE restent dans le `match` (gardes). WM_UIA_ACTION reste dans `systeme.rs`, séparé de GETOBJECT : décision close. | Moyen : cycle de vie, `sous_modale`, libération de `Fenetre` |
| 4 | Souris | **Fait le 30/11** (12 bras, deux fichiers) : `messages/souris.rs` (MOUSEMOVE, MOUSELEAVE, CAPTURECHANGED, KILLFOCUS \| CANCELMODE, MBUTTONUP, XBUTTONUP, MOUSEWHEEL) et `messages/clics.rs` (LBUTTONDOWN, RBUTTONDOWN, CONTEXTMENU, LBUTTONDBLCLK, LBUTTONUP). SETCURSOR (garde) et le bras INITMENUPOPUP \| DRAWITEM \| MEASUREITEM \| MENUCHAR restent dans le `match`. | Élevé : glisser, lasso, capture |
| 5 | Clavier | **Fait le 30/11** (3 bras, `messages/clavier.rs`) : KEYDOWN \| SYSKEYDOWN (`bras_keydown`, d'un seul tenant), CHAR, SYSCHAR. Garde SC_KEYMENU et ERASEBKGND restent dans le `match`. | Élevé : le plus gros bras |
| 6 | Dessin | **Fait le 30/11** (1 bras, `messages/dessin.rs`) : PAINT (`bras_paint`, d'un seul tenant, BeginPaint/EndPaint appariés dans le bras). ERASEBKGND reste dans le `match` (une ligne). | Moyen : `unsafe` de rendu, DPI |

Fin visée : `procedure.rs` ≈ 300 lignes (garde-fous + dispatch), chaque fichier de famille < 900 lignes. **Atteinte le 30/11** : `procedure.rs` fait 306 lignes (2 781 au départ), le plus gros fichier de famille 625 lignes (`clics.rs`). `WM_KEYDOWN`
pourra ensuite être redécoupé en sous-fonctions (palette, renommage, modales…) dans un lot à part, jamais dans le
même que le déplacement.

## Critère d'acceptation, à chaque lot

1. `cargo build --release` sans avertissement ; `cargo test --release` : **au moins 1623 passés**, 0 échec.
2. Aucune ligne de logique modifiée : `git diff --stat` montre des déplacements ; relecture `rust-reviewer`
   (Win32, `unsafe`, ordre des messages) avant le commit.
3. Les familles 3 à 6 : capture au clavier avec `/snapshot` ; ce qui exige la souris (glisser, lasso, molette, menu
   contextuel) va dans la liste de l'auteur.
4. Un commit local par lot ; `installer.ps1` ; liste des vérifications manuelles de l'auteur.

## Ce qui n'est pas dans ce plan

Aucun nouveau test unitaire des familles (les bras dépendent de `HWND` réels) ; couvrir par des fonctions pures
extraites plus tard. Pas de découpage de `rendu.rs`, `app.rs` ni `palette.rs`. Pas d'effet attendu sur la taille de
l'exe, à vérifier (mesure avant / après chaque lot, budget 5,7 Mo à confirmer).

## Risques connus

- Une fonction extraite change l'inlining : LTO peut déplacer la taille de l'exe de quelques Ko ; mesurer.
- Un bras qui emprunte `f = etat_de(hwnd)` puis rappelle `procedure` indirectement (`SendMessage`) : l'extraction ne
  change pas l'emprunt, mais la relecture le vérifie.
- `panic = abort` : une erreur de recopie ne se rattrape pas à l'exécution ; d'où les lots petits et les tests.
