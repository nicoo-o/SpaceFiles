# Plan « Santé du PC » : graphiques en direct + nettoyage automatique (écrit le 23/11/2026)

Statut : **proposé, accords de l'auteur du 23/11/2026 notés en § 1 ; rien n'est codé.** Il prolonge la phase E de
`PLAN-ACTION-ESPACE-TERMINAL.md` (pages ANALYSE, NETTOYAGE, PROGRAMMES, DÉMARRAGE, MÉMOIRE, OUTILS déjà faites).

## 1. Ce que l'auteur a voulu (réponses du 23/11/2026)

| Sujet | Décision |
|---|---|
| Graphiques | Mémoire en direct, disque en direct, évolution de l'espace libre, et aussi processeur et réseau : les quatre tuiles du Gestionnaire des tâches |
| Où | Nouvelle **page ESPACE « vue d'ensemble »** à courbes, en première page ; les pages actuelles deviennent les détails |
| Ambition | ESPACE devient une section **« Santé du PC »**, accessible depuis le volet gauche et Ctrl+K ; **l'explorateur de fichiers reste l'écran principal** |
| Automatisation | Ne rien réinventer : ajouter l'automatisation à ce qui existe (installateurs déjà installés, Téléchargements, doublons, caches de NETTOYAGE) |
| Déclencheurs | Disque presque plein (seuil réglable), planning, bouton **« Tout nettoyer »** |
| Sécurité de l'auto | **Aperçu puis validation en un clic.** Seuls les caches reconstruits seuls partent sans demander. Tout le reste va à la Corbeille |
| Historique | Relevé **horaire par le résident**, conservé 90 jours |

## 1 bis. Avis extérieur du 23/11/2026 : ce qui a changé dans ce plan

Un avis extérieur (texte collé par l'auteur) a été relu point par point ; ce qui suit est **retenu et déjà reporté plus bas**.
Son verdict : « plan validé, avec réserves » ; son avertissement central : **ne pas faire de SpaceFiles un assemblage de petits
logiciels** (règle ajoutée en § 5 : toute fonction renforce l'explorateur et ne le ralentit jamais).

| Point de l'avis | Verdict | Où |
|---|---|---|
| CPU : séparer utilisateur / noyau / inactif | **Retenu et vrai** : le temps « noyau » de `GetSystemTimes` **contient** l'inactif ; sans le retrancher, la courbe est fausse | S0 |
| Mémoire : ne pas additionner des catégories qui se chevauchent | Retenu | S0, S1 |
| Disque : débit, temps actif et espace libre séparés | Retenu | S0 |
| Réseau : interfaces physiques seulement | Retenu (`GetIfTable2` liste aussi les interfaces virtuelles et la boucle locale) | S0 |
| Volumes identifiés par leur identité Windows, pas la lettre ; trous dans l'historique | Retenu | S2, § 6 |
| Téléchargements « jamais ouverts » : date de dernier accès peu fiable | **Retenu, plan corrigé** : la règle se fonde sur âge, taille et emplacement, et affiche la raison | S3 |
| Doublons : ne pas garder le plus ancien par défaut | **Retenu, ma proposition initiale est retirée** | S3, § 6 |
| Installateurs « déjà installés » : indication, jamais preuve ; jamais supprimés seuls | Retenu (déjà « non cochée » en § 5, renforcé) | S3, § 5 |
| Inactivité : jamais un déclencheur de suppression | **Retenu** : elle peut seulement préparer un aperçu | S4, § 6 |
| Déclencheurs : disque plein, planning, « Tout nettoyer » = aperçu et attente | Retenu (c'était déjà la règle) | S4 |
| Budget 400 ms : distinguer chaud / froid, médiane / p95 ; 240 Hz : mesurer aussi 60 / 120 / 144 Hz ; exe 5,5 Mo non absolu | Retenu | O0, O1, O3, O4 |
| O0 avant S0 | **Retenu** (sans chiffre de départ, le coût de l'échantillonneur ne se mesure pas) | § 7 |
| Accessibilité : terminal, graphiques en texte, progression, focus, AZERTY, 100 / 150 / 200 % | Retenu (déjà en partie) ; ajout terminal et notifications | A0, A2 |
| Tout raccourci individuel obligatoire | **Refusé en partie** : tout ce qui est pertinent est dans Ctrl+K ; un raccourci seulement pour les actions principales | A5, F4 |
| 3 gestes maximum | Retenu pour les tâches courantes seulement | F1 |
| Inno Setup ; signature ; tests de mise à jour depuis plusieurs versions | Retenu (la décision I1 reste à l'auteur) | I1, I3 |
| 59 idées : classer, ne pas tout lancer | **Retenu** : trois niveaux ; N33, N37, N43, N45–N47, N54, N57 sont à reconsidérer | § 4 octies |
| N39 : une synchronisation n'est pas une sauvegarde | Retenu : suppressions non répercutées, versions gardées | N39 |
| N45 / N47 : serveur local strict | Retenu : interface choisie, jeton à usage unique, expiration courte, arrêt automatique | N45, N47 |
| Convertisseurs : une famille à la fois ; détecter les codecs ; documents après étude séparée | Retenu | § 4 octies bis |

**Non repris** : le texte de l'avis parle d'une stabilisation « issue de l'audit précédent » ; je n'ai pas relu `AUDIT.md` pour
dire ce qui reste ouvert (R52 et R53 le sont, à remesurer en O0) : l'étape 1 de l'ordre (§ 7) le fera.

## 2. Ce que font les meilleurs outils (recherche du 23/11/2026) et ce qu'on en retient

- **Gestionnaire des tâches, onglet Performance** : liste à gauche de tuiles avec une petite courbe (CPU, mémoire, disque, réseau en
  pourcentage ou en débit), détail à droite avec une courbe de **60 secondes**, le CPU en deux tons (noyau / utilisateur), la mémoire
  avec sa composition ; **deux courbes pour le disque** ([Microsoft](https://techcommunity.microsoft.com/blog/askperf/finally-a-windows-task-manager-performance-tab-blog/375332),
  [Windows Central](https://www.windowscentral.com/how-use-windows-10-task-manager-monitor-system-performance)). → Notre vue d'ensemble
  reprend cette structure (tuiles + détail), avec le style de l'app.
- **WizTree / WinDirStat / SpaceSniffer** : carte de l'espace (treemap) très rapide, doublons, actions de nettoyage
  ([AlternativeTo](https://alternativeto.net/software/windirstat/)). → On a déjà la carte, l'arbre, les types et les gros fichiers ;
  ce qui manque est le **lien entre la vue et l'action** (une ligne « 3,2 Go récupérables » qui mène au nettoyage).
- **Storage Sense (Windows)** : seul à tourner seul sur planning (jour, semaine, mois, ou **quand l'espace manque**), pour les
  temporaires, la Corbeille et les Téléchargements anciens ([Winaero](https://winaero.com/run-storage-sense-automatically-windows-10)).
  Critique connue : il peut effacer des fichiers que l'on voulait garder. → Notre réponse : **aperçu et validation**, Corbeille.
- **CCleaner / BleachBit** : règles par catégorie, planification surtout payante ou par le planificateur de Windows
  ([Gitnux](https://gitnux.org/best/disk-cleanup-utility-software/)). → On garde nos catégories fermées (liste blanche), pas de
  « nettoyeur de registre ».

## 3. Style et ergonomie (à respecter partout)

- Fond noir opaque, police **Doto**, mesures de `theme.rs` en DIP, une couleur d'accent, texte en MAJUSCULES pour les libellés courts,
  français partout. Courbes tracées en Direct2D (`ID2D1PathGeometry` ou segments), **aucune dépendance nouvelle**.
- Courbe : trait fin blanc doux, remplissage à 15 % d'opacité, quadrillage très faible ; l'accent (rouge Nothing) seulement pour une valeur
  qui passe un seuil (disque > 90 %, mémoire > 90 %). Aucun dégradé criard, pas d'animation de décoration : seule la courbe qui avance.
- Tout au **clavier d'abord** (Haut/Bas = tuile, Tab = détail, 1 à 4 = période) ; la souris (clic sur une tuile) vient avec les mêmes
  cibles que les listes existantes (`cible_liste`). Ce qui demande la souris est noté pour l'auteur (jamais simulée).
- Mêmes cartes de confirmation et mêmes boutons que NETTOYAGE (`bouton_nettoyage`, `NET_*`).

## 4. Feuille de route

Chaque étape se termine seule (règle n° 1 d'`AGENTS.md`) : `cargo test`, `cargo build --release`, capture au clavier, rapport avec chiffres.

| Étape | Contenu | Critère d'acceptation |
|---|---|---|
| **S0 Échantillonneur** | Module `src/sante/` : CPU (`GetSystemTimes`, noyau / utilisateur), mémoire (`GlobalMemoryStatusEx`, `GetPerformanceInfo`), disque (compteurs de performance du disque, débit lecture / écriture et temps actif), réseau (`GetIfTable2`, **interfaces physiques seulement** : ni boucle locale ni virtuelles). **CPU : le temps noyau de `GetSystemTimes` contient l'inactif ; utilisateur = utilisateur, noyau = noyau − inactif, inactif séparé.** **Mémoire : une composition sans recouvrement** (utilisée / cache / libre, jamais des catégories qui se chevauchent). **Disque : débit, temps actif et espace libre restent trois mesures distinctes.** Anneau de **60 points à 1 s**, minuterie **active seulement page affichée** (règle de désabonnement d'`AGENTS.md`) | Tests de l'anneau (bornes, trous) ; coût CPU de l'échantillonnage **mesuré** page ouverte et fermée ; exe ≤ 5 500 000 o |
| **S1 Vue d'ensemble** | Nouvelle page 0 « Vue d'ensemble » : à gauche cinq tuiles à mini-courbe (CPU, Mémoire, Disque par lecteur, Réseau, Espace libre) ; à droite le détail de la tuile choisie avec courbe 60 s, chiffres, composition mémoire (utilisée / cache / libre), deux courbes disque | Capture au clavier de chaque tuile ; test de navigation ; rien ne tourne hors de la page |
| **S2 Historique de l'espace libre** | Relevé **horaire** par le résident dans `%LOCALAPPDATA%\SpaceFiles\espace-historique.bin` (format borné, 90 jours, rotation), courbe 7 / 30 / 90 jours avec repères « nettoyage fait ce jour-là » lus dans le journal. **Chaque volume est identifié par son identité Windows (GUID de volume), pas par sa lettre** ; un volume disparu garde son historique grisé ; **un relevé manquant (résident fermé, veille) est un trou affiché comme tel, jamais une valeur inventée ni interpolée** | Fichier < 100 Ko mesuré ; mémoire du résident mesurée avant / après (budget 16 Mo) ; test de rotation et de fichier corrompu |
| **S3 Règles de nettoyage** | Page « Automatique » : une ligne par règle, activée ou non, seuil réglable. Règles : **installateurs déjà installés** (`.exe` `.msi` `.msix` de Téléchargements dont le programme figure dans le registre PROGRAMMES, plus vieux que N jours ; **simple proposition, jamais supprimés seuls** : l'utilisateur peut garder un ancien installateur, une version portable ou un paquet pour une autre machine), **Téléchargements anciens** (âge, taille et emplacement ; **la date de dernier accès n'est pas utilisée** car Windows la met à jour de façon peu fiable ; chaque ligne affiche **pourquoi** elle est proposée), **doublons** (`doublons.rs` : SHA-256 complet, comparaison des métadonnées, affichage de tous les emplacements, **un exemplaire à conserver proposé avec sa raison mais jamais « le plus ancien » d'office**, validation de l'utilisateur, jamais tous supprimés), **caches sûrs** (modèles de NETTOYAGE). Chaque règle sait **prévisualiser** (liste, taille) avant d'agir | Une règle ne supprime rien sans passer par la porte `est_autorise` / garde équivalente ; tests de refus (chemin hors dossier, fichier récent, dernier exemplaire) |
| **S4 Déclencheurs** | Seuil de remplissage (réutilise la mesure de `disk.low`), planning (chaque semaine / mois / à l'ouverture de session ; **l'inactivité ne déclenche jamais une suppression, elle peut seulement préparer un aperçu**), bouton **« Tout nettoyer »** qui joue toutes les règles activées avec bilan avant / après. L'auto prépare l'aperçu puis **attend un clic** ; les caches seuls partent seuls ; tout le reste vers la Corbeille ; journal consultable | Test : aucune suppression hors caches sans validation ; journal écrit ; annulation par la Corbeille vérifiée sur fichier jetable |
| **S5 Intégration** | Entrée dans le volet gauche et dans Ctrl+K, notification « 8 installateurs, 3,2 Go à nettoyer » (alerte vers SpaceNotch : **autre dépôt, contrat à mettre à jour d'abord**), polish, captures | Captures avant / après ; liste de rodage F1 pour la souris |

Ordre conseillé : S0 → S1 (le gain visible) → S3 → S4 → S2 → S5. S2 peut passer avant S3 si l'historique compte plus.

## 4 bis. Idées ajoutées le 23/11/2026 (acceptées par l'auteur)

| Idée | Où dans la feuille de route | Critère d'acceptation |
|---|---|---|
| **A. Lien courbe → action** : la tuile dit « −12 Go en 3 jours, surtout Téléchargements » et un geste mène à la page qui règle le problème | S1 (texte) + S2 (données) | Le texte n'apparaît que s'il s'appuie sur deux relevés réels ; sinon rien |
| **B. Prévision de saturation** : « C: pleine dans environ 23 jours à ce rythme », simple droite de tendance sur le relevé horaire | S2 | Test sur série synthétique ; rien affiché sous 7 jours de relevés |
| **C. Journal « Ce que j'ai nettoyé »** : date, ce qui est parti, Go rendus, bouton « Restaurer depuis la Corbeille » | S4 | Restauration vérifiée sur fichier jetable |
| **D. Score de santé sur 100** (option) : espace libre, mémoire, démarrage, caches, avec la liste de ce qui le baisse ; jamais de faux problème | après S4, si l'auteur le veut | Chaque point retiré a une raison affichée |
| **E. Pic expliqué** : un clic sur la courbe montre les programmes les plus gourmands à cet instant | `docs/IDEES.md` (coût d'instantané à mesurer) | — |
| **F. Qui a grossi** : les 3 dossiers qui ont le plus grossi depuis la dernière analyse | `docs/IDEES.md` | — |
| **G. Mode jeu / présentation** : aucun automatisme ni échantillonnage en plein écran ou en appel | S4 (inactivité) | Test : déclencheur refusé en plein écran |
| **H. Santé du disque physique** (SMART, température) | `docs/IDEES.md` ; à vérifier : Windows l'expose-t-il sans droits administrateur ? | — |

À ne jamais faire : nettoyeur de registre, « optimiseur » qui promet de la vitesse, notifications répétées.

## 4 ter. Isolation mémoire : ce qui reste en mémoire quand ESPACE est fermé

Question de l'auteur (23/11/2026). Constat **lu dans le code, non mesuré** : l'état de la page (`f.espace`, un `espace::Etat`)
est un champ permanent de la fenêtre. `quitter_espace` (`src/commandes/espace_page.rs`) ne fait que naviguer ailleurs ; l'état,
dont l'arbre d'analyse, les listes de programmes et de démarrage, ne se libère donc **pas** en quittant : il est remplacé à la
prochaine entrée. L'isolation n'est pas totale aujourd'hui. Le code des pages, lui, est dans l'exe et n'occupe que des pages
mappées, sans coût tant qu'il ne s'exécute pas.

Règles pour la suite (condition d'acceptation de S0) :
1. **Quitter la page libère son état** : `f.espace = Etat::nouveau()` (ou équivalent) à la sortie, y compris l'arbre d'analyse
   si l'index n'est pas réutilisé ailleurs ; vérifier d'abord ce que l'index partagé garde.
2. **L'échantillonneur n'existe que page affichée** : minuterie arrêtée, anneau de 60 points libéré à la sortie, aucun fil.
3. **Le relevé horaire** (S2) est la seule chose qui tourne hors page, dans le résident : réveil, mesure, écriture, rien gardé.
4. **Mesure obligatoire** : working set du résident (budget 16 Mo) et de la fenêtre, page jamais ouverte / ouverte / refermée,
   chiffres dans le rapport de S0. Sans ces trois chiffres, S0 n'est pas terminé.

## 4 quater. Optimisation générale de l'app (ajoutée le 23/11/2026)

**Décisions de l'auteur (23/11/2026)** : les quatre objectifs sont voulus (démarrage, mémoire, fluidité, taille de l'exe) ;
**aucun effet visible accepté** (un gain qui dégrade un chiffre existant ou une fonction est refusé) ; le **résident reste tel
quel**, on le mesure seulement.

**Point de départ (relevés anciens de `AUDIT.md`, 02 et 03/11, à refaire en O0)** : démarrage fenêtre 514 ms à chaud
(p95 574) et 920 ms à froid pour un budget de 400 ms (R52) ; mémoire privée de la fenêtre 82,13 Mo à 10 000 éléments pour un
budget de 80, dont ~76 Mo de coût fixe, 33 fils, ~720 handles, cause non cherchée (R53) ; exe 5 302 272 o pour 5 500 000 ;
résident ~16 Mo de working set.

**Ce que la recherche web apporte** (23/11/2026)
- *Compilation* : `codegen-units = 1`, LTO, `panic = "abort"` et `strip` sont déjà en place ; le guide
  [min-sized-rust](https://github.com/RunOnceEx/min-sized-rust) et le [Rust Performance Book](https://nnethercote.github.io/perf-book/build-configuration.html)
  décrivent le reste. Le seul levier non essayé ici : **un `opt-level` différent par dépendance** (par exemple `s` pour `regex`,
  qui n'est pas dans le chemin du défilement) en gardant `2` pour notre code. À mesurer, pas à supposer.
  Le `panic_immediate_abort` des guides exige un compilateur *nightly* : **refusé** (build non reproductible).
- *Mémoire* : `EmptyWorkingSet` / `SetProcessWorkingSetSize(-1, -1)` ([Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-emptyworkingset))
  vide le working set, mais les pages reviennent à la demande (coût en défauts de page au réveil) : **cela masque le chiffre
  sans le baisser vraiment, donc refusé comme « optimisation »**. Le bon levier est de ne pas allouer ce qui ne sert pas et de
  libérer à la sortie des pages ([guide Microsoft](https://learn.microsoft.com/en-gb/windows/apps/performance/disk-memory) :
  réduire le travail et libérer les ressources en arrière-plan).
- *Listage des dossiers* : `FIND_FIRST_EX_LARGE_FETCH` ([Microsoft](https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-findfirstfileexw),
  [Raymond Chen](https://devblogs.microsoft.com/oldnewthing/20131024-00/?p=2843)) n'aide que pour **énumérer un dossier entier
  dans un fil de fond** ; il pénalise une énumération abandonnée en route, et on évite toute énumération sur le fil d'interface.
  Un index par journal USN ne convient qu'à la recherche et exige l'administrateur : **non retenu** pour les vues de dossier.

| Étape | Contenu | Critère d'acceptation |
|---|---|---|
| **O0 Remesurer** | Relancer `tools/bench/lancement.ps1` et `tools/bench/fenetre.ps1`, mesurer l'exe et le résident ; écrire le tableau de départ daté dans `docs/` (les chiffres de `AUDIT.md` ont trois semaines et l'exe a grossi) | Tableau avec commande et résultat exact ; première image mesurée ou dite « non mesurée » |
| **O1 Démarrage** | Chronométrer les phases entre le processus et la fenêtre visible, puis reculer ce qui n'est pas nécessaire à la première image (WebView2 est déjà à la demande ; vérifier terminal, OCR, polices, index, lecture des réglages, liens avec SpaceNotch) | 400 ms **à chaud, en médiane et en p95**, et le démarrage **à froid** annoncé à part (920 ms en R52) ; sinon écart chiffré par phase ; aucune fonction retirée ni dégradée pour tenir un chiffre |
| **O2 Mémoire** | Chercher les ~76 Mo de coût fixe par mesure avant / après chaque étape d'initialisation (fabriques Direct2D / DirectWrite, polices, caches, tampons) et les 33 fils (qui les crée, lesquels peuvent être créés à la demande) ; libération de l'état de page à la sortie (§ 4 ter) | Mémoire privée à 10 000 éléments ≤ 80 Mo, chiffres avant / après par cause |
| **O3 Fluidité** | Vérifier où et comment dossiers et gros dossiers sont listés ; si ce n'est pas déjà fait : fil de fond, grands tampons pour les dossiers entiers seulement | p95 du défilement sous le budget d'image du 240 Hz (≈ 4,17 ms), **coût complet du rendu** et pas seulement la fonction de dessin, **aussi mesuré à 60, 120 et 144 Hz** ; mêmes chiffres de bancs qu'avant à 5 % près |
| **O4 Taille de l'exe** | Audit de ce qui pèse (fonctionnalités `windows` inutiles, `regex`, code mort) ; essai d'un `opt-level` par dépendance | Exe plus petit **et** défilement inchangé ; sinon changement refusé et noté comme les lots 17 d'`ORDRE.md`. **Le plafond de 5,5 Mo n'est pas sacré** : on ne dégrade ni fiabilité ni fonction pour le tenir ; le dépasser demande l'accord de l'auteur, chiffre à l'appui |
| **O5 Garde-fou** | Un script de bancs unique qui compare aux budgets (démarrage, mémoire, défilement, exe) et dit « dépassé » ou « tenu » | Lancé avant chaque commit de la feuille « Santé du PC » ; un chiffre qui se dégrade bloque le lot |

Ordre : **O0 avant S0** (sans lui, aucun gain n'est prouvable ni le coût de l'échantillonneur), puis S0 ; O1 et O2 peuvent ensuite s'appuyer sur S0 ; O3 et O4 en dernier.
**À ne pas faire** : trimer le working set pour « faire baisser le chiffre », compresser l'exe avec un empaqueteur (faux positifs
d'antivirus et démarrage plus lent : à ne tenter que mesure à l'appui), passer l'opt-level global à `s` (déjà refusé au lot 17).

## 4 quinquies. Audit d'accessibilité et raccourcis (ajouté le 23/11/2026)

**Départ lu dans le code (non testé avec un lecteur d'écran dans cette session)** : `src/accessibilite.rs` décrit déjà la fenêtre
à UI Automation (fenêtre, liste à une ligne par élément, barre d'état, pastilles d'opération) ; `reglages.rs` touche au contraste
élevé. Rien ne dit que les pages ESPACE (programmes, démarrage, mémoire, outils) ni le terminal sont décrits : **à vérifier**.
**Recherche** : une interface dessinée à la main n'est visible d'un lecteur d'écran que par un fournisseur UI Automation
(`WM_GETOBJECT`, `IRawElementProviderSimple`), et Microsoft fournit un exemple pour Direct2D
([vue d'ensemble des fournisseurs](https://learn.microsoft.com/en-us/windows/win32/WinAuto/uiauto-providersoverview),
[bonnes pratiques](https://learn.microsoft.com/en-us/dotnet/framework/ui-automation/accessibility-best-practices),
[exemples](https://learn.microsoft.com/en-us/windows/win32/winauto/samples-entry)). L'outil Inspect de Microsoft montre ce que
voit UI Automation.

| Étape | Contenu | Critère d'acceptation |
|---|---|---|
| **A0 Inventaire** | Liste de chaque écran et page (explorateur, volet, double panneau, aperçu, terminal, palette, réglages, pages ESPACE, nouvelle vue d'ensemble) avec ce que UI Automation y expose (nom, rôle, état) | Tableau « écran × nom × rôle × motif » rempli depuis l'outil Inspect ; trous listés (**le terminal et chaque graphique y figurent explicitement**) |
| **A1 Clavier seul** | Chaque action de chaque écran atteignable sans souris ; ordre de tabulation logique ; **focus visible** partout ; aucun piège (touche qui ne sort pas) | Parcours écrit « tâche → touches », 0 impasse ; impasses corrigées ou notées |
| **A2 Lecteur d'écran** | Essai avec Narrator (et NVDA si installé) sur 6 tâches : ouvrir un dossier, copier, lire une page ESPACE, confirmer un nettoyage, lire une courbe, fermer | Chaque tâche faisable à l'oreille ; **les courbes ont un équivalent texte** (« Processeur 34 %, mémoire 61 % ») ; les nouvelles pages ESPACE sont décrites ; **la progression des opérations et les notifications sont annoncées** au lecteur d'écran |
| **A3 Contraste et couleurs** | Mesurer le rapport de contraste de la palette (texte gris sur noir, accent rouge) contre WCAG 2.2 AA (4,5:1 texte, 3:1 éléments) ; aucune information portée par la seule couleur (seuil de courbe = couleur **et** libellé) | Tableau des paires mesurées ; paires sous le seuil corrigées dans `theme.rs` ou justifiées |
| **A4 Mouvement et taille** | « Réduire les animations » de Windows respecté (R10 d'`IDEES.md`, à confirmer dans le code) ; texte et interface à 100 / 150 / 200 % ; zoom de l'interface | Captures aux trois échelles sans coupure de texte ; animation coupée quand Windows le demande |
| **A5 Raccourcis** | Table de **tous** les raccourcis existants tirée du code (**on n'exige pas un raccourci par commande** : toute commande pertinente est dans Ctrl+K, seules les actions principales ont un raccourci), conflits (entre eux, avec Windows, avec SpaceNotch : Alt+Espace lui appartient), et **clavier AZERTY** : une touche de ponctuation placée autrement ou qui exige Maj est un défaut. Aide des raccourcis en surcouche, cherchable | Table générée par test (une commande **sans entrée de palette** fait échouer le test ; un raccourci n'est exigé que pour les actions principales) ; 0 conflit |

Un défaut trouvé n'est pas corrigé sur place : il est noté, classé (bloquant / gênant / mineur) et traité dans l'ordre.

## 4 sexies. Audit de la facilité d'accès des fonctions et des panneaux (ajouté le 23/11/2026)

Question : **combien de gestes faut-il à quelqu'un qui découvre l'app pour trouver et lancer chaque fonction ?**
Une recherche web de comparaison (Directory Opus, Total Commander, Files, OneCommander, XYplorer :
[TechRadar](https://www.techradar.com/best/the-best-file-manager), [Windows Report](https://windowsreport.com/dual-pane-file-managers-windows-10/))
montre que les gestionnaires riches se font reprocher d'être **puissants mais difficiles à explorer** ; notre atout est la palette
Ctrl+K, à condition qu'elle liste tout.

| Étape | Contenu | Critère d'acceptation |
|---|---|---|
| **F0 Carte des fonctions** | Inventaire (tiré du code, pas de mémoire) des fonctions, panneaux et pages : où elles vivent, comment on y arrive (volet, barre, menu, palette, raccourci) | Tableau fonction × chemins d'accès ; fonctions **sans entrée de palette** ou **sans raccourci affiché** listées |
| **F1 Mesure des gestes** | Pour 15 tâches types (ouvrir ESPACE, nettoyer Téléchargements, ouvrir le terminal, changer de vue, renommer par lot, trouver les doublons…) : nombre de touches ou de clics depuis l'écran de départ | Objectif : **3 gestes ou moins pour les tâches courantes** (les opérations complexes peuvent en demander davantage), et toute fonction atteignable par Ctrl+K |
| **F2 Découvrabilité** | Chaque entrée de palette affiche son raccourci ; états vides qui disent quoi faire ensuite (« Aucun doublon : lancer une analyse ») ; infobulles au clavier ; visite guidée de 3 écrans au premier lancement, passable | Captures des états vides ; la visite se passe au clavier et ne revient pas |
| **F3 Cohérence des panneaux** | Mêmes touches pour Haut / Bas / Entrée / Échap / Tab dans tous les panneaux (listes, pages ESPACE, terminal, palette) ; même carte de confirmation pour toute action destructrice | Table touche × panneau sans cas particulier non justifié |
| **F4 Garde-fou** | Test automatique : toute commande déclarée apparaît dans la palette avec un libellé français et, si elle en a un, son raccourci | Le test échoue si une commande est introuvable (même principe que le test du reflet) |

## 4 septies. Installeur pour installer depuis GitHub (ajouté le 23/11/2026)

**Situation** : aujourd'hui l'installation se fait par `installer.ps1` et `desinstaller.ps1` dans un zip portable
(`docs/PLAN-GITHUB.md`, `docs/installation.md`) ; l'installeur copie `spacefiles.exe` et l'icône dans
`%LOCALAPPDATA%\Programs\SpaceFiles`, recrée le raccourci et ferme l'ancien résident. **But** : un seul fichier
`SpaceFiles-Setup-<version>.exe` sur la page des releases GitHub, qu'on lance d'un double clic (lien « Télécharger » du README),
sans passer par PowerShell.

**Recherche** ([comparatif WiX / Inno Setup](https://www.advancedinstaller.com/versus/wix-toolset/wix-toolset-vs-inno-setup-packaging-tool.html),
[guide Microsoft du paquetage](https://learn.microsoft.com/nb-no/windows/apps/package-and-deploy/packaging/)) : **Inno Setup** est
décrit comme le plus simple à écrire ; **WiX** (paquet MSI) convient aux besoins très personnalisés mais est plus lourd à mettre en
place ; **MSIX** donne installation et désinstallation propres mais **exige un certificat de signature**. Un script Inno Setup peut
installer sans droits administrateur (`PrivilegesRequired=lowest`, à vérifier dans la documentation officielle avant de s'y fier).
Notre exe n'est **pas signé** (SmartScreen avertira : `docs/release/signature-et-mises-a-jour.md`).

| Étape | Contenu | Critère d'acceptation |
|---|---|---|
| **I0 Parité** | Lister **tout** ce que `installer.ps1` et l'application écrivent (fichiers, raccourcis, clés HKCU, démarrage du résident) et tout ce que `desinstaller.ps1` retire | Liste exacte ; l'installeur final doit faire la même chose, ni plus ni moins |
| **I1 Choix de l'outil** | Décision de l'auteur (question ci-dessous) | Choix écrit ici |
| **I2 Fabrication** | Script `tools/install/` qui produit `SpaceFiles-Setup-<version>.exe` depuis l'exe de `cargo build --release` ; **installation par utilisateur, sans administrateur**, dans `%LOCALAPPDATA%\Programs\SpaceFiles` ; entrée « Applications installées » de Windows ; options : raccourci du menu Démarrer, lancement avec Windows (résident) ; mode silencieux pour winget ; **désinstallation qui garde les données** sauf case cochée | Installé puis désinstallé sur ce PC : export du registre HKCU et liste des fichiers **avant / après identiques** |
| **I3 Mise à jour** | Relancer l'installeur sur une version plus récente remplace l'ancienne (ferme le résident, conserve réglages et index) | Mise à jour **depuis plusieurs anciennes versions** (pas seulement une installation neuve) : réglages intacts ; signature numérique envisagée (sans elle SmartScreen avertit, l'installeur n'y change rien) |
| **I4 Page GitHub** | Le README (anglais et français) pointe vers le Setup et garde le zip portable pour qui veut ; SHA-256 des deux dans `SHA256SUMS.txt` ; texte SmartScreen | Téléchargement depuis la page publiée, comparaison du SHA-256 |
| **I5 Diffusion** | `gh release create` et, plus tard, manifeste winget : **chaque geste vers GitHub demande l'accord de l'auteur** (jamais de push de `main`) | Accord noté pour chaque publication |

Contraintes : l'outil de fabrication (par exemple Inno Setup) est un **outil de build**, pas une dépendance de l'app (taille de
l'exe inchangée) ; son téléchargement demandera l'accord de l'auteur ; Windows 11 **Famille** n'a pas Windows Sandbox, donc les essais
se font sur ce PC avec comparaison avant / après, et sur un faux profil quand c'est possible.

## 4 octies. Nouvelles directions, sans IA (choisies par l'auteur le 23/11/2026)

**Règle : aucune IA** (ni modèle, ni service en ligne qui « devine » : seulement des règles, des mesures et des API Windows).
Une soixantaine d'idées ont été proposées en 16 questions et **59 sont retenues** ; celles déjà présentes dans `docs/IDEES.md`
ont été écartées avant la question. Chaque idée devient une étape qui se termine seule (critère : test, mesure ou capture,
rapport avec chiffres), **dans l'ordre : S0–S5, puis A/F (audits), puis I (installeur), puis ces idées par thème**. Aucune n'est
codée ; les points marqués « à vérifier » sont des risques techniques à lever *avant* d'estimer.

| Thème | Idées retenues | À vérifier avant de coder |
|---|---|---|
| **Retrouver et ranger** | N1 fichiers orphelins (vides, raccourcis cassés, dossiers vides) ; N2 recherche en langage simple (« gros pdf avant 2024 », « > 100 Mo ») | N2 : grammaire écrite et testée sur 30 phrases ; reste déterministe |
| **Sécurité et vie privée** | N3 retirer EXIF/GPS sur copie ; N4 vérifier une empreinte SHA-256 collée ; N5 rapport des dossiers où « Tout le monde » écrit ; N6 partages ouverts de ce PC et connexions | N5, N6 : lecture seule des droits et sessions SMB (API `NetShareEnum`, `NetSessionEnum`) |
| **Disques et matériel** | N7 santé SMART (température, usure, erreurs) avec alerte ; N8 test de débit USB/NAS ; N9 Go écrits par jour ; N10 température du PC | N7 : lecture SMART sans pilote et sans administrateur ? ; N10 : Windows expose-t-il la température sans pilote ? (sinon abandon, noté) |
| **Organisation** | N11 espaces de travail nommés (onglets + volet + vue) ; N12 modèles de dossier ; N13 bacs de tri (une touche = un dossier) ; N14 copier le chemin en formats (Windows, WSL, `file://`, UNC) | |
| **Ergonomie clavier** | N15 historique visuel cherchable de tous les dossiers visités ; N16 sélection par motif (`*.jpg`, « tout sauf ») ; N17 actions personnalisées au clic droit | N17 : liste fermée de variables (`{fichier}`, `{dossier}`), aucune commande saisie ne passe par un shell |
| **Visualiser** | N18 photos par date EXIF ; N19 comparer deux images (zoom synchronisé) ; N20 lecteur de journaux qui suit la fin avec filtre ; N21 colonnes calculées (durée vidéo, dimensions, pages) | N21 : coût de lecture des métadonnées sur gros dossiers (mesurer, charger en fond) |
| **Réseau** | N22 données par appli sur 30 jours ; N23 scanner le réseau local (NAS, partages) ; N24 réveil du NAS (Wake-on-LAN) ; N25 courbe de latence vers le NAS | N22 : source des compteurs par appli sans administrateur ; N24 : adresse MAC enregistrée une fois |
| **Outils** | N26 empreintes dans les propriétés (SHA-256, SHA-1, MD5) ; N27 aperçu CSV/JSON en tableau ; N28 « Ouvrir ici dans… » (terminal, WSL, éditeur) ; N29 liens symboliques, jonctions, liens durs (voir et créer) | N29 : créer un lien symbolique exige le mode développeur ou l'élévation |
| **Santé du PC** | N30 plantages récents (journal Windows) ; N31 rapport hebdomadaire ; N32 mesure du démarrage de Windows ; N33 anciens pilotes du dépôt | N33 : retrait par `pnputil` élevé, carte de confirmation, jamais de pilote en cours d'usage |
| **Nettoyage étendu** | N34 caches de jeux (shaders, lanceurs) ; N35 photos quasi-identiques (empreinte visuelle classique, pas d'IA) ; N36 gros fichiers oubliés (> 1 Go, pas ouverts depuis un an) | N35 : taux de faux positifs mesuré sur un jeu de photos ; jamais de suppression sans aperçu côte à côte |
| **Automatisation** | N37 action à l'insertion d'une clé USB ; N38 alerte « gros fichier apparu » ; N39 sauvegarde planifiée vers le NAS avec comparaison ; N40 ligne de commande (`spacefiles --nettoyer`, `--rapport`) | N37 : événement système plutôt que sondage ; N39 : réutilise « comparer puis synchroniser » (Z8) |
| **Windows et écosystème** | N41 glyph de nettoyage sur la pastille SpaceNotch ; N42 tuile « disque presque plein » dans le Hub ; N43 entrée « Analyser ici » dans le menu de l'Explorateur Windows ; N44 raccourci global vers la page santé | N41, N42 : changent le contrat `docs/ecosystem/protocol.md` **d'abord** et touchent le dépôt `dynamic iland windows` (accord de l'auteur) ; N43 : clé HKCU |
| **Partage** | N45 transfert par QR code (petit serveur local temporaire) ; N46 zip avec mot de passe ; N47 lien temporaire sur le réseau local | N45 : générateur de QR écrit en interne (aucune dépendance) ; serveur limité au réseau local, un seul fichier, durée courte, jeton aléatoire ; N46 : chiffrement AES (le chiffrement ZipCrypto est faible) — dépendance à justifier |
| **Personnalisation** | N48 thèmes importables (le style Nothing reste par défaut) ; N49 barre d'outils au choix ; N50 trois densités d'affichage ; N51 export / import de tous les réglages (E19b) | N48 : le fichier de thème ne peut pas désactiver le contraste minimal de l'audit A3 |
| **Fiabilité** | N52 démarrage de secours après un plantage (sans index ni résident) ; N53 rapport de support local sans donnée personnelle ; N54 reprise d'une copie interrompue ; N55 temps restant lissé sur les dernières secondes | N54 : `IFileOperation` ne reprend pas ; peut exiger une copie maison (perd l'annulation) : décision à reposer |
| **Infos sur les fichiers** | N56 qui utilise ce fichier (Gestionnaire de redémarrage, aussi pour V15) ; N57 versions précédentes (clichés instantanés) ; N58 chemins de plus de 260 caractères ; N59 espace réellement occupé (compression NTFS, liens durs) | N57 : la protection du système est souvent désactivée ; l'état vide dit comment l'activer |

**Classement après l'avis extérieur** (l'auteur garde la main ; ce n'est pas une liste à finir d'un coup, mais une réserve) :

| Niveau | Idées |
|---|---|
| **1 · à faire d'abord** (forte valeur, risque faible) | N1, N2, N3, N4, N11, N12, N14, N16, N20, N27, N28, N52, N53, N55, N56 |
| **2 · après stabilisation** | N5, N6, N7, N10, N18, N19, N22, N23, N29, N35, N39, N48 |
| **3 · à reconsidérer avant tout travail** (risque ou maintenance) | N33 (pilotes : risque système), N37 (action automatique à l'insertion USB : comportement inattendu), N43 (menu Windows), N45 / N47 (serveur réseau), N46 (chiffrement, dépendance), N54 (reprise de copie), N57 (clichés Windows) |
| **Non classées** (pas jugées par l'avis, à classer au moment de choisir) | les autres : N8, N9, N13, N15, N17, N21, N24, N25, N26, N30, N31, N32, N34, N36, N38, N40, N41, N42, N44, N49, N50, N51, N58, N59 |

Garde-fous ajoutés : **N39** n'est pas une sauvegarde si elle répercute les suppressions : la copie vers le NAS ne supprime rien et
garde des versions, ou elle ne s'appelle pas « sauvegarde » ; **N45 et N47** : serveur lié à **une seule interface choisie**, jeton
aléatoire **à usage unique**, expiration courte, arrêt automatique ; **N23** limité au réseau demandé.

Ces idées respectent les règles du projet : aucune action destructrice sans carte de confirmation ni aperçu, Corbeille par
défaut, désabonnement quand la page n'est plus affichée, et **chaque dépendance nouvelle** (QR, zip chiffré, SMART) est
justifiée avec mesure avant / après de l'exe (5,30 Mo au dernier commit) et de la mémoire du résident.

### 4 octies bis. Convertisseurs de fichiers (décisions du 23/11/2026)

Décisions de l'auteur : **quatre familles** (images étendues, audio, vidéo, documents) ; accès par **clic droit CONVERTIR ▸**,
**palette Ctrl+K** et **un raccourci clavier** (pas de page dédiée) ; résultat **à côté de l'original, jamais d'écrasement**
(`nom (2).ext`), original gardé, option de l'envoyer à la Corbeille après ; moteur : Windows seul quand c'est possible, et
**ffmpeg téléchargé à la demande** (l'installeur I existe pour ça : case « convertisseurs vidéo et audio » proposée à l'installation
ou au premier usage).

| Famille | Formats visés | Moteur | À vérifier |
|---|---|---|---|
| **Images** | PNG, JPG, WebP, HEIC, AVIF, BMP, ICO, TIFF ; redimensionner, qualité | Windows (WIC) ; HEIC et AVIF demandent les extensions Windows installées | Quels codecs sont réellement présents sur Windows 11 Famille : lister par test |
| **Audio** | MP3, AAC/M4A, WAV, FLAC, OGG | MP3, AAC, WAV : Windows (Media Foundation) ; FLAC, OGG : ffmpeg | Écriture MP3 par Media Foundation à confirmer |
| **Vidéo** | MP4, MKV, WebM, GIF animé, extraire le son | ffmpeg | Voir ci-dessous |
| **Documents** | Markdown / texte / HTML vers PDF, PDF vers images, CSV vers JSON, zip vers 7z | En interne autant que possible : PDF vers images par `Windows.Data.Pdf` ; le reste demande une dépendance à justifier | Écrire un PDF n'a pas d'API Windows simple ; lister le choix avant de promettre |

**Parcours à l'écran** (à confirmer par captures à chaque étape, en style Nothing) :
1. Clic droit sur un ou plusieurs fichiers → `CONVERTIR ▸` : le sous-menu **ne liste que les formats possibles pour ce type** ;
   un format qui exige ffmpeg absent est grisé avec « ffmpeg requis : le télécharger ».
2. Choix d'un format → petite carte : qualité ou taille, destination (à côté), case « envoyer l'original à la Corbeille après »
   (décochée) ; **Entrée** lance, **Échap** annule.
3. File d'opérations existante pour la progression (barre, annulation, temps restant lissé N55) ; résultat sélectionné dans la liste
   à la fin ; échec = message en français dans la barre d'état et ligne au journal, jamais un plantage (`panic = "abort"`).
4. Palette : « convertir en mp3 », « convertir en png » s'applique à la sélection ; raccourci : ouvre la carte de l'étape 2.

**ffmpeg** : jamais embarqué dans l'exe (taille inchangée). Téléchargement **avec l'accord explicite de l'auteur** à l'écran
(nom, source, taille), somme SHA-256 vérifiée, rangé dans `%LOCALAPPDATA%\SpaceFiles\outils`, lancé par chemin absolu, jamais par le PATH,
arguments fixes tirés d'une liste fermée (aucune ligne de commande saisie). **À vérifier avant** : la licence du build choisi (LGPL ou
GPL), la source officielle, et que le téléchargement par l'installeur reste une case décochée par défaut.

Étapes **une famille à la fois, jamais en parallèle** : **C0** test des codecs présents sur ce PC (tableau) ; le sous-menu
n'affiche **que les formats réellement détectés** sur la machine ; **C1** images (WIC) ; **C2** audio Windows ; **C3** carte de
conversion et file ; **C4** téléchargement et vérification de ffmpeg ; **C5** vidéo et audio ffmpeg ; **C6 documents : d'abord une
étude écrite séparée** (moteur choisi, dépendance justifiée), aucune promesse de « conversion universelle » avant elle.
Critère de chaque étape : un fichier de chaque format converti puis ouvert, original intact (somme avant / après identique), `cargo test`
et `cargo build --release` lus, capture de la carte.

## 4 nonies. Deux bogues signalés à l'usage (25/11/2026) et audit de la même famille

Constat de l'auteur, en utilisant l'app. Les pistes ci-dessous viennent d'une lecture rapide du code (Grep, pas encore de
reproduction) : ce sont des **hypothèses à confirmer par un test**, pas des causes prouvées.

### B1 · Clé USB : non affichée à l'insertion, erreur « lecteur non lu », éjection impossible

| Symptôme | Piste dans le code (à confirmer) |
|---|---|
| La clé n'apparaît pas quand on l'insère ; au redémarrage de l'app elle est là et utilisable | `GetLogicalDrives` / `GetLogicalDriveStringsW` ne sont lus qu'à certains moments (`dossier.rs:1058`, `index.rs:196`, `corbeille.rs:103`) et **aucun `WM_DEVICECHANGE`** ni abonnement équivalent n'existe dans `src/` : la liste des lecteurs n'est jamais rafraîchie à l'arrivée ou au retrait |
| Erreur « le lecteur n'est pas lu » à l'insertion | Probable : l'app touche le volume (icône, taille, index) **avant** qu'il soit monté et prêt ; l'erreur n'est pas rattrapée par une nouvelle tentative |
| Éjection impossible tant que SpaceFiles est ouvert | Probable : une poignée reste ouverte sur la clé. Candidats : surveillance du dossier affiché (`surveillance.rs`, `navigateur.rs`), **index récursif par disque avec `ReadDirectoryChangesW`** (`index.rs:700`), miniatures ou aperçus, dossier courant sur la clé |

Étapes (une seule à la fois, comme le reste du plan) :

- **B1a · Reproduire et prouver** : avec une vraie clé, noter ce qui se passe ; lister les poignées ouvertes sur la lettre
  (outil Windows en lecture seule : Moniteur de ressources ou `handle.exe`, avec l'accord de l'auteur pour tout téléchargement).
  Livrable : tableau « poignée / fichier de code / pourquoi ouverte ».
- **B1b · Arrivée et retrait** : écouter `WM_DEVICECHANGE` (`DBT_DEVICEARRIVAL`, `DBT_DEVICEREMOVECOMPLETE`) sur la fenêtre, ou
  `RegisterDeviceNotification` sur les volumes ; au message, **attendre que le volume soit prêt** (nouvelle tentative bornée,
  jamais bloquante pour l'interface), puis rafraîchir la liste des lecteurs sans rien perdre de la vue en cours. Aucun
  message d'erreur tant que la tentative bornée n'est pas épuisée ; une erreur finale dit la vraie cause.
- **B1c · Éjection** : à `DBT_DEVICEQUERYREMOVE`, **lâcher toutes les poignées** de l'app sur ce volume (surveillance, index,
  miniatures) et ne pas bloquer le retrait ; si le dossier affiché est sur la clé, revenir sur un dossier sûr. Ajouter un
  « Éjecter » dans le menu du lecteur qui appelle l'API Windows et dit **quel processus bloque** si l'éjection échoue.
- **B1d · Index des disques amovibles** : ne pas indexer récursivement un disque amovible sans accord ; si indexé, poignée
  fermée au retrait. À trancher avec l'auteur (voir §6, question 6).
- **Critères de réussite** : insertion → le lecteur apparaît en moins de 2 s sans erreur ; retrait propre sans « éjecter »
  bloqué avec l'app ouverte (vue sur la clé, puis vue ailleurs) ; aucun message d'erreur parasite ; test automatique de la
  logique de rafraîchissement (liste avant / après) ; le geste physique d'insertion reste à l'auteur (rodage F1).

### B2 · Gel de l'app en ouvrant certains fichiers (surtout `.ipt`, Autodesk Inventor)

| Symptôme | Piste dans le code (à confirmer) |
|---|---|
| L'app gèle quand on ouvre un `.ipt`, reste inutilisable tant qu'Inventor est ouvert ; arrêt de la tâche obligatoire | `systeme.rs:207` `lancer` appelle **`ShellExecuteW` sur le fil d'interface**, avec une garde modale. Le Shell peut attendre l'application (démarrage lent d'Inventor, échange DDE/COM) : pendant ce temps la boucle de messages ne tourne plus |
| Reste gelée même après l'ouverture | Piste secondaire : l'app est aussi **propriétaire** de la fenêtre passée à `ShellExecuteW` (`hwnd`), donc une boîte d'Inventor ou du Shell la verrouille ; vérifier aussi les autres appels du même genre (`systeme.rs:216`, `commandes/mod.rs:20`, `programmes.rs:214`, `eco/ouvrir.rs`) |

Étapes :

- **B2a · Reproduire** : ouvrir un `.ipt` ; pendant le gel, prendre une **vidéo/capture sans souris** et un vidage de piles du
  processus (Gestionnaire des tâches → « Créer un fichier de vidage », ou `procdump`, avec accord de l'auteur) pour voir
  **où le fil d'interface attend**. Livrable : la ligne exacte, avant tout correctif.
- **B2b · Correctif prévu (à valider contre B2a)** : lancer **hors du fil d'interface** (fil dédié avec COM initialisé en
  STA, `ShellExecuteExW` avec `SEE_MASK_FLAG_NO_UI` selon le cas), **sans fenêtre propriétaire**, sans attendre la fin ; le
  résultat revient par un message à la fenêtre (barre d'état, journal) ; un **délai maximal** affiche « ouverture en cours… »
  puis un message au lieu de figer. Même règle pour tous les appels du Shell qui peuvent attendre une autre application.
- **B2c · Garde-fou général** : un **chien de garde** de l'interface (la boucle de messages n'a pas répondu depuis N secondes →
  ligne dans `journal.txt` avec la pile ou le nom de l'opération en cours). Avantage : le prochain gel s'explique tout seul.
- **Critères de réussite** : ouvrir un `.ipt` ne bloque plus la fenêtre (la navigation répond pendant que l'application
  démarre) ; mesure : temps de réponse à une touche pendant l'ouverture < 100 ms ; test automatique sur la fonction de
  lancement (appel non bloquant, délai respecté, erreur rendue) ; essais avec d'autres types lents (gros `.dwg`, `.sldprt`, un
  `.docx` d'un Office déjà fermé).

### Audit L · erreurs de logique et de code de la même famille (lecture seule, rapport `docs/audit/`)

Les deux bogues ont la **même racine** : l'interface suppose que le Shell et le matériel répondent vite, et ne se
resynchronise pas avec le monde extérieur. L'audit cherche tous les endroits où ce défaut peut se reproduire.

| Étape | Contenu | Livrable / preuve |
|---|---|---|
| **L0 · Fil d'interface** | Inventaire de **tout appel potentiellement bloquant** exécuté sur le fil d'interface : `ShellExecute*`, `SHFileOperation`, `IFileOperation`, `SHGetFileInfo`, `GetFileAttributes`/`FindFirstFile` sur lecteur réseau ou amovible, `WaitFor*`, `Command::output`, E/S sur les menus contextuels (`IContextMenu`), poignées COM | Tableau « appel / fichier:ligne / peut attendre quoi / sur quel fil / correctif » |
| **L1 · Événements du système** | Tout ce qui **change hors de l'app** et que l'app doit apprendre : lecteurs, réseau, veille/reprise, changement de DPI ou d'écran, session verrouillée, dossier supprimé sous l'app, lecteur réseau déconnecté. Pour chacun : y a-t-il un abonnement, que se passe-t-il sinon ? | Tableau « événement / abonnement existant / comportement observé / manque » |
| **L2 · Poignées et verrous** | Toute poignée gardée longtemps (surveillance, index, miniatures, aperçus, flux, tubes) : **qui la ferme, quand**, et empêche-t-elle de supprimer, renommer ou éjecter ? | Tableau « poignée / durée de vie / partage accordé / fermée quand » |
| **L3 · Erreurs et état d'attente** | Toute erreur d'E/S qui devient un message brut, un `unwrap`, un état « bloqué » sans sortie ; absence de nouvelle tentative ; durée maximale ; message qui n'explique pas la cause | Liste classée « sûr / à corriger / à discuter » |
| **L4 · Concurrence et ordre** | Course entre le fil d'interface et les fils de fond (index, miniatures, minuteries) ; messages envoyés à une fenêtre détruite ; liste modifiée pendant qu'elle est parcourue ; état partagé sans verrou | Liste avec scénario de reproduction par cas |
| **L5 · Applications tierces** | Comportement avec les logiciels qui ont leurs propres lenteurs : Autodesk (`.ipt`, `.dwg`, `.sldprt`), Office, visionneuses PDF, éditeurs lancés à froid ; fichier ouvert dans une autre application puis déplacé ou supprimé depuis SpaceFiles | Tableau de cas manuels pour l'auteur (essais réels) + cas auto simulables |
| **L6 · Banc de gel** | Test automatisé : une fausse application lente (processus qui répond après 10 s) lancée par la fonction d'ouverture ; **la boucle de messages doit répondre pendant ce temps** ; idem pour une E/S simulée lente | Test dans `cargo test`, nombre de tests qui monte |

Règles : **lecture seule** pour L0 à L4 ; un constat n'est « bogue » que s'il a un scénario de reproduction ou une ligne de
code citée ; les corrections se font **un lot à la fois** avec un test qui échoue d'abord (skill `diagnosing-bugs`) ;
aucun essai ne touche la souris de l'auteur ni les données des apps ; clés USB, `.ipt` et lecteurs réseau demandent du
**matériel de l'auteur** : ces essais vont dans sa liste de rodage.

## 4 decies. Catalogue d'audits supplémentaires (choisis par l'auteur le 25/11/2026)

Cinq tours de questions ; l'auteur a retenu **tous les audits proposés**, puis demandé un tour de plus centré sur le design,
l'identité, l'originalité, l'animation et les fonctions. Les audits déjà présents restent : **A** (accessibilité, § 4 quinquies),
**F** (facilité d'accès, § 4 sexies), **L0–L6** (logique, gel, poignées, § 4 nonies), **O** (optimisation, § 4 quater), plus la
relecture Win32 (`rust-reviewer`). Ce catalogue en ajoute **72**, rangés en 8 familles. Un audit déjà couvert en partie par L est
marqué « complète L… » : on ne le refait pas, on l'étend.

**Méthode commune (décision de l'auteur : lecture seule, rapport)**
- Aucun code modifié pendant un audit. Livrable : `docs/audit/<id>-<sujet>.md` avec, pour chaque constat, une **preuve** (commande
  lancée et sa sortie, ou `fichier:ligne`, ou capture) et une gravité (**bloquant / important / mineur**). Un constat sans preuve n'est pas listé.
- Les corrections viennent **après**, par lots validés par l'auteur, chacune avec un test qui échoue d'abord (skill `diagnosing-bugs`).
- Un outil à installer (`cargo-audit`, `cargo-deny`, `cargo-geiger`, `cargo-fuzz`, `cargo-mutants`, `cargo-llvm-cov`, `procdump`, Application Verifier,
  Windows Performance Analyzer) : **accord de l'auteur avant chaque installation**, version et source notées dans le rapport.
- Aucun essai ne touche la souris de l'auteur ni `%APPDATA%` / `%LOCALAPPDATA%` des apps : faux profil (`APPDATA` redirigé,
  `SPACEFILES_SANS_REGISTRE=1`). Ce qui exige du matériel ou une personne (clé USB, `.ipt`, utilisateurs, plusieurs écrans) va
  dans la **liste de rodage de l'auteur**, jamais « vérifié » par l'agent.
- Un audit de **design** compare à des captures prises par `/snapshot` (clavier seulement) et lues par le sous-agent `regard` au-delà de deux images.

### QS · Sécurité (12)

| Id | Audit | Méthode et source | Critère de fin |
|---|---|---|---|
| QS1 | **Surface d'attaque** : tubes nommés Eco, processus élevé (UAC), lignes de commande construites, chargement de DLL | Inventaire des points d'entrée ; DLL : chemin complet ou `LOAD_LIBRARY_SEARCH_SYSTEM32` (Trail of Bits) ; arguments d'outils externes d'une liste fermée | Tableau « entrée / qui peut l'atteindre / validation / manque » |
| QS2 | **Modèle de menaces STRIDE** | Schéma des flux (fenêtre, résident, processus élevé, tubes, SpaceNotch, Hub) ; chaque tube = un flux traversant une frontière de confiance ; ACL, identité du client, taille des messages (Microsoft, ThreatLocker) ; compléter QS1 | Une ligne par menace (usurpation, altération, répudiation, fuite, déni de service, élévation) avec la parade ou le manque |
| QS3 | **Liens symboliques, jonctions, TOCTOU** | CWE-1386 : suivre ou non une jonction avant suppression, copie, nettoyage, espace ; ouvrir avec `FILE_FLAG_OPEN_REPARSE_POINT` et vérifier la balise (ZDI) ; vérification puis action non atomique ; RedirectionGuard (MSRC) | Aucune suppression ni nettoyage ne sort du dossier choisi par un lien ; test avec une jonction piégée dans un faux profil |
| QS4 | **Chaîne d'approvisionnement** | `cargo audit` (RustSec), `cargo deny` (licences, sources, interdits), `cargo geiger` (volume d'unsafe), `cargo-auditable` ; installeur et ffmpeg (SHA-256, source) ; note : un audit propre ne dit pas si une dépendance est encore maintenue | Liste « dépendance / version / avis / licence / maintenue ? » ; budget d'exe de la dépendance |
| QS5 | **Vie privée des données locales** | Tout ce qui est écrit sur disque (journal, historique, index, miniatures, récents), contenu des chemins personnels, aucune télémétrie, durée de conservation, effacement en un geste | Tableau « fichier / contenu / durée / effaçable » ; confirmation écrite : rien ne sort de la machine |
| QS6 | **Secrets et identifiants** | Mots de passe et clés SFTP/réseau : Gestionnaire d'identification ou DPAPI plutôt qu'un fichier clair ; absents du journal, des captures, des vidages ; effacés en mémoire | Aucun secret retrouvé par recherche dans `%APPDATA%`, journal et vidage de test |
| QS7 | **Réseau, TLS, clés d'hôte** | SFTP : vérification des clés d'hôte (première connexion, changement), algorithmes faibles refusés, délais ; téléchargements (ffmpeg, mises à jour) en HTTPS avec SHA-256 vérifié | Tableau des connexions sortantes ; test de clé d'hôte modifiée |
| QS8 | **Mark of the Web** | Flux `Zone.Identifier` des fichiers téléchargés : conservé ou perdu en copie, déplacement, conversion (C1–C5) ; avertissement à l'ouverture d'un exécutable téléchargé | Cas copie/déplacement/archive documentés ; la marque n'est jamais retirée par l'app sans geste explicite |
| QS9 | **Flux, droits, attributs** | Flux de données alternatifs, ACL en copie, cachés/système/lecture seule, BitLocker/EFS, propriété, copie vers FAT/exFAT qui perd des métadonnées | Tableau « opération / ce qui est conservé / ce qui est perdu / message affiché » |
| QS10 | **Actions destructrices** | Toute action qui supprime, écrase ou déplace (nettoyage S3, doublons, OUTILS, vidage) : confirmation, aperçu, Corbeille d'abord, annulation, journal de ce qui a été fait ; cartes sans libellé doux trompeur | Aucune suppression définitive sans carte nommant les fichiers et leur nombre ; journal relu |
| QS11 | **Antivirus et logiciels de sécurité** | L'app ressemble-t-elle à un logiciel malveillant (index récursif, élévation, tubes, démarrage automatique) ; essais avec Defender et Smart App Control, jamais d'exclusion à la place de l'auteur | Rapport « comportement / risque de faux positif / atténuation » |
| QS12 | **Sécurité du dépôt et des outils** | Script `publier.sh` (branche `public`), secrets et noms locaux dans l'historique git, hooks, permissions de l'agent, jetons GitHub, qui peut pousser quoi | Recherche de secrets sur tout l'historique du dépôt public ; liste des droits ; rien de personnel ne fuit |

### QF · Fiabilité et robustesse (9)

| Id | Audit | Méthode | Critère de fin |
|---|---|---|---|
| QF1 | **Fichiers hostiles** | Fichiers corrompus ou énormes, noms réservés (`CON`, `NUL`), chemins très longs, archives piégées ; `cargo-fuzz` (libFuzzer) sur les analyseurs ; `panic = abort` ferme l'app sans message : aucun `unwrap` sur une entrée externe | Fuzz de chaque analyseur sans plantage sur une durée fixée ; cas piégés devenus tests |
| QF2 | **Intégrité des données** | Copie, déplacement, annulation interrompus, coupure de courant, disque plein, conflits, Corbeille, clé arrachée en plein transfert | On ne perd ni ne corrompt jamais un fichier ; vérification de taille et d'empreinte sur les scénarios simulables |
| QF3 | **Résident longue durée** | Fuites de mémoire et de poignées, veille/reprise, journal qui grossit, minuteries cumulées ; mesures à 1 h, 24 h, 7 jours (complète O2 et § 4 ter) | Courbes mémoire / poignées / threads sans dérive ; budget de ~16 Mo tenu |
| QF4 | **Instances multiples** | Plusieurs fenêtres, fenêtre + résident, deux sessions Windows, même fichier de réglages écrit par deux processus, ordre de démarrage | Écriture atomique ou verrou prouvé ; aucun réglage perdu dans le scénario de course |
| QF5 | **Reprise après plantage** | Ce qui est restauré (onglets, dossier, sélection) après fermeture brutale ou arrêt de la tâche ; opérations laissées à moitié ; fichiers temporaires orphelins | Reprise propre au lancement suivant ; nettoyage des orphelins ; plus besoin de « tuer la tâche » sans perte |
| QF6 | **Pannes matérielles** | Disque en erreur, disque plein, clé arrachée, réseau coupé en plein transfert, batterie faible, horloge fausse (complète B1 et L1) | Chaque panne a un message vrai et aucune perte de donnée |
| QF7 | **GPU et affichage** | Perte du périphérique Direct2D (pilote réinitialisé, GPU hybride, veille), Bureau à distance, machine virtuelle sans accélération, écran branché/débranché à chaud, HDR | Recréation des ressources de rendu sans quitter l'app ; test de perte de périphérique simulée |
| QF8 | **Unsafe et Miri** | Inventaire de chaque bloc `unsafe` avec son invariant écrit ; `cargo geiger` ; Miri sur les fonctions pures ; Application Verifier / PageHeap sur l'exe pour poignées et tas | Chaque `unsafe` a un commentaire d'invariant ; 0 défaut de tas en PageHeap |
| QF9 | **Concurrence** | Courses sur les files de messages, verrous tenus pendant un appel Win32, ordre d'acquisition, blocages mortels entre fil d'interface et fils de fond ; modèles `loom` sur les structures partagées (complète L4) | Graphe « verrou / fil / appel bloquant » sans cycle ; tests `loom` des files |

### QC · Compatibilité et interopérabilité (8)

| Id | Audit | Méthode | Critère de fin |
|---|---|---|---|
| QC1 | **Compatibilité Windows** | Windows 10 / 11 et versions de compilation, DPI mixtes, plusieurs écrans, AZERTY/QWERTY, langue d'affichage différente, antivirus, profil sans droits, disque système non `C:` | Matrice « fonction × configuration » : essayé / non essayé |
| QC2 | **Noms et Unicode** | Accents, émojis, normalisation NFC/NFD, majuscules/minuscules, espace ou point final, caractères bidirectionnels, tri naturel (`fichier2` avant `fichier10`) | Jeu de noms piégés (QP3) passé partout : liste, tri, renommage, recherche, copie |
| QC3 | **Dates et formats régionaux** | Fuseaux et heure d'été, dates nulles ou futures, séparateurs décimaux, unités (Ko/Kio), langue Windows ≠ français | Aucun affichage faux sur dates extrêmes ; unités documentées |
| QC4 | **Presse-papiers et glisser-déposer** | Copier/coller avec l'Explorateur Windows et d'autres apps (formats, fichiers virtuels, copier vs déplacer, annulation), glisser vers ou depuis un navigateur ou une archive | Tableau « source / cible / résultat / écart avec l'Explorateur » |
| QC5 | **Association de fichiers** | « Ouvrir avec », programmes par défaut, extensions sans application, fichiers sans extension, raccourcis `.lnk` cassés, `.url`, liens symboliques (complète B2) | Chaque cas ouvre, propose ou explique, sans geler |
| QC6 | **Session Windows** | Verrouillage, changement d'utilisateur, déconnexion, arrêt avec opération en cours, démarrage avec Windows sur disque lent, mode sans échec, Bureau à distance | Aucune opération perdue ni fenêtre fantôme ; ordre de démarrage mesuré |
| QC7 | **Environnements restreints** | Compte standard, stratégie d'entreprise, chemins redirigés (Documents sur OneDrive), profil itinérant, dossier utilisateur avec accents ou espaces | L'app démarre et dit ce qui lui manque ; aucun chemin codé en dur |
| QC8 | **Matériel varié** | Petits et très grands écrans, 240 Hz et 60 Hz, tactile et stylet, HDD lent, peu de mémoire, processeur ancien (complète O3) | Seuils minimaux écrits ; dégradation douce plutôt que plantage |

### QA · Architecture, données et production (6)

| Id | Audit | Méthode | Critère de fin |
|---|---|---|---|
| QA1 | **Contrat écosystème** | Versions différentes des apps Space* qui dialoguent, message inconnu ou trop gros, app absente ou plantée, manifeste périmé, `shared.json` corrompu ou écrit en même temps (`docs/ecosystem/protocol.md`, `src/eco/`) ; deux dépôts concernés : plan commun avec l'auteur avant tout code | Test « version N parle à version N−1 » ; message inconnu ignoré proprement |
| QA2 | **Réglages et migration** | Fichier de réglages corrompu ou écrit à moitié, anciennes versions, valeurs hors limites, migration depuis `NothingExplorer`, retour en arrière après mise à jour ratée | Aucun réglage invalide ne bloque le démarrage ; sauvegarde du dernier bon fichier |
| QA3 | **Dette d'architecture** | Dépendances circulaires entre modules, fichiers trop longs (`procedure.rs` 1 863 lignes), couplage fenêtre/logique ; graphe `graphify` | Carte des modules ; 5 refontes classées par valeur, aucune lancée sans accord |
| QA4 | **Reproductibilité du build** | Deux compilations donnent le même exe, outils figés (`rust-toolchain`), `Cargo.lock` à jour, options release (LTO, `panic = abort`) documentées avec leur effet | Empreinte identique sur deux builds propres, ou écart expliqué |
| QA5 | **Mise à jour et distribution** | Faux positifs antivirus et SmartScreen, signature, mise à jour sans perte de réglages, retour à la version précédente, intégrité de l'installeur (complète I1–I3) | Parcours installation → mise à jour → retour décrit et testé |
| QA6 | **Juridique et licences** | Licence du dépôt public, compatibilité avec les dépendances et la police Doto, ffmpeg GPL/LGPL, mentions obligatoires, marques (nom SpaceFiles, icônes) | Fichier de licences de tiers généré ; aucune incompatibilité ; conseil juridique à demander si doute |

### QX · Scénarios réels et bon voisinage (10)

| Id | Audit | Méthode | Critère de fin |
|---|---|---|---|
| QX1 | **Cloud et fichiers fantômes** | OneDrive et placeholders (balise de reparse) : l'ouverture ou la miniature déclenche un téléchargement, copie/suppression qui échoue plus souvent, taille affichée vs sur disque (Microsoft) | Aucun téléchargement involontaire ; état « en ligne seulement » visible |
| QX2 | **Réseau et lecteurs distants** | SFTP, partages SMB, lecteurs mappés déconnectés, délais maximaux, reprise après coupure ; aucun gel de l'interface (même racine que B2 et L0) | Un lecteur mort ne fige jamais la fenêtre ; délai et message vrais |
| QX3 | **Charge extrême** | Dossier d'un million de fichiers, 40 niveaux, noms de 255 caractères, 10 000 sélectionnés, copies de plusieurs To | Mémoire, temps de réponse et annulation mesurés à chaque palier |
| QX4 | **Extensions du Shell tierces** | Menus contextuels de logiciels installés (Autodesk, archiveurs, clouds) qui plantent ou sont lents, icônes de superposition, visionneuses qui verrouillent les fichiers (complète L5) | Une extension lente n'immobilise pas l'interface ; menu chargé hors fil d'interface ou avec délai |
| QX5 | **Bon citoyen Windows** | Priorité basse du résident, E/S en arrière-plan, mode économie (EcoQoS), disque non saturé au démarrage, stratégies d'alimentation respectées | Mesures CPU/E/S au repos et au démarrage |
| QX6 | **Latence perçue** | Temps entre une touche et l'effet visible, défilement fluide dans un grand dossier, premier affichage avant la fin de la lecture, retour immédiat à chaque clic | Table « geste / latence médiane et p95 » ; budget < 100 ms ; complète O3 |
| QX7 | **Annulation et progression** | Toute opération longue est annulable, a une progression vraie, ne bloque rien ; échec partiel d'un lot expliqué ligne par ligne ; reprise possible | Tableau « opération / annulable / progression / échec partiel » |
| QX8 | **Indexation et recherche** | Exactitude de l'index (fichier absent, renommé, déplacé), coût de maintien, disques lents ou amovibles (B1d), résultats périmés, mémoire de l'index | Comparaison index / disque sur un jeu d'essai ; dérive nulle après renommages |
| QX9 | **Traces de performance** | Mesures ETW/WPA du démarrage et du rendu, profil d'allocations, temps sur le fil d'interface, médiane et p95 contre les budgets (alimente O0–O5) | Rapport chiffré daté ; aucun budget annoncé sans mesure |
| QX10 | **Énergie et batterie** | Réveils inutiles du résident, minuteries, charge CPU/GPU au repos, comportement sur batterie et en économiseur d'énergie | Compte de réveils par minute au repos ; objectif écrit |

### QD · Design, identité, tendances (12)

| Id | Audit | Méthode | Critère de fin |
|---|---|---|---|
| QD1 | **Identité visuelle Nothing** | L'app est-elle reconnaissable en une capture sans le nom ? Inventaire de la signature : noir opaque, police Doto, points, monochrome, accent ; écarts entre écrans, ce qui dilue ou trahit le style | Fiche d'identité d'une page (les 6 traits de signature) et liste des écrans qui s'en écartent |
| QD2 | **Originalité et positionnement** | Comparaison honnête avec l'Explorateur Windows 11 (nouveau WinUI), Files, Directory Opus, Total Commander, Xplorer² : ce que SpaceFiles fait de différent, ce qu'il copie, ce qui manque | Tableau de différenciation à 3 colonnes : unique / à parité / en retard |
| QD3 | **Modernité et tendances UI** | Écart avec les tendances actuelles (coins arrondis, volet double, barre omnibox, aperçus, palette de commandes, modes de vue) ; ce qui fait daté ; ce que le style refuse volontairement | Trois listes : à adopter, à refuser (raison écrite), à étudier ; rien n'est adopté sans accord |
| QD4 | **Système de design** | Jetons (couleurs, espacements, rayons, tailles de texte, ombres) listés depuis `theme.rs` ; valeurs en double ou hors système ; composants différents pour la même fonction | Table des jetons ; chaque valeur « en dur » repérée par Grep est classée |
| QD5 | **Animations et mouvement** | Inventaire de chaque animation : durée, courbe, utilité (guide l'œil ou décore ?), cohérence entre écrans, 240 Hz sans saccade, option mouvement réduit, aucune animation qui retarde une action | Tableau « animation / durée / courbe / rôle / verdict » ; vidéo ou suite de captures lue par `regard` |
| QD6 | **Hiérarchie visuelle** | Sur chaque écran : ce qui attire l'œil d'abord, densité d'information, alignements, groupes, états vides, états de chargement et d'erreur dessinés ou oubliés | Une capture annotée par écran + liste d'états manquants |
| QD7 | **Ton, textes et icônes** | Voix de l'app (courte, directe, menus en majuscules), même mot pour une même chose partout, icônes d'un seul style, libellés compréhensibles sans manuel | Glossaire des termes (un mot = une chose) ; écarts listés |
| QD8 | **Cohérence entre apps Space\*** | SpaceFiles, SpaceNotch, Hub, SpaceHub : mêmes jetons, même ton, mêmes gestes ; une famille reconnaissable ou quatre styles qui divergent ? (touche aux autres dépôts : lecture seule) | Tableau comparatif des jetons et gestes entre apps |
| QD9 | **Fidélité à la maquette v6** | Rendu comparé à la maquette (couleurs, espacements, police Doto, états survol / focus / désactivé) ; captures avant/après lues par `regard` | Liste d'écarts mesurés en DIP |
| QD10 | **Messages d'erreur** | Chaque erreur dit quoi, pourquoi, que faire ; aucun code brut ; textes cohérents ; ce qui arrive quand l'utilisateur annule | Inventaire de tous les messages (Grep) classés bon / à réécrire |
| QD11 | **Clavier, thèmes, contraste** | Navigation complète au clavier, contraste élevé de Windows, thème clair/sombre système, taille de police système, mouvement réduit (complète A) | Parcours clavier sans piège ; contraste vérifié par mesure |
| QD12 | **Premier lancement** | Parcours d'un nouvel utilisateur : premier démarrage, démarrage avec Windows, désinstallation propre (aucun résidu registre, raccourci ou tâche) (complète I0–I5) | Parcours chronométré en 3 captures ; aucun résidu après désinstallation |

### QU · Fonctions et usage réel (8)

| Id | Audit | Méthode | Critère de fin |
|---|---|---|---|
| QU1 | **Inventaire et fonctionnement** | Liste de chaque fonction (menu, palette, raccourci, page) avec un test : fait-elle ce qu'elle annonce ? Fonctions mortes, cassées, à moitié branchées (ex. filtre écrit non branché) | Tableau « fonction × preuve » (test, commande ou capture) ; aucune ligne « supposé » |
| QU2 | **Parcours cognitif par tâche** | 25 tâches réelles (retrouver un fichier, renommer en lot, libérer de l'espace, ouvrir un terminal ici…) ; à chaque étape : voit-il quoi faire, le fait-il, voit-il que ça a marché ? | Tableau par tâche : gestes, hésitations, échec possible |
| QU3 | **Modèle mental et attentes** | Habitudes de l'Explorateur Windows (Ctrl+C/V, F2, Suppr, glisser-déposer, clic droit, Alt+Gauche) : chaque écart est voulu et expliqué, ou c'est un piège | Liste des écarts classés « voulu » / « à corriger » |
| QU4 | **Découvrabilité** | Comment l'utilisateur apprend-il qu'une fonction existe (menu, palette, aide, indice, premier usage) ; fonctions cachées au clavier seulement | Fonctions sans aucun chemin de découverte listées |
| QU5 | **Essais d'utilisabilité** | 5 personnes qui ne connaissent pas l'app font 8 tâches, on note blocages et hésitations (méthode des 5 utilisateurs) | Protocole et grille prêts pour l'auteur ; **essai humain, jamais simulé par l'agent** |
| QU6 | **Charge cognitive** | Nombre de choix par écran, jargon, réglages qui exigent une décision, valeurs par défaut, options supprimables ou cachables | Un chiffre par écran et une liste de simplifications proposées |
| QU7 | **Cas d'usage de l'auteur** | Journal d'usage de l'auteur (Inventor, projets, USB, nettoyage) : gestes quotidiens lents, répétitifs ou absents ; idées déduites de l'usage réel | Dix gestes quotidiens notés par l'auteur ; chacun chronométré avant/après |
| QU8 | **Motifs trompeurs et confiance** | Aucune action qui trompe (bouton qui supprime sous un nom doux), pas de confirmation inutile ni absente, l'app dit toujours ce qu'elle fait à l'ordinateur (complète QS10) | Liste des boutons et confirmations passés en revue |

### QP · Qualité et processus (7)

| Id | Audit | Méthode | Critère de fin |
|---|---|---|---|
| QP1 | **Code et tests** | Dette technique, `clippy`, code mort, tests fragiles ou inutiles, zones sans test, doublons de logique | Liste classée ; le nombre de tests (1 369 au dernier commit) ne baisse pas |
| QP2 | **Qualité des tests** | Couverture (`cargo llvm-cov`), tests de mutation (`cargo-mutants` : un test qui ne détecte aucune modification du code ne vaut rien), tests de propriétés (`proptest`) sur analyseurs et chemins | Score de mutation par module ; 10 tests faibles réécrits |
| QP3 | **Jeu d'essai réaliste** | Jeu de fichiers et dossiers reproductible (noms piégés, liens, grosses arborescences, formats Inventor/Office) utilisé par tous les audits, **hors des vraies données de l'auteur** | Jeu généré par script, décrit, versionné ; sert à QC2, QX3, QS3 |
| QP4 | **Tests de régression** | Quels bogues passés (R52, R53, gel, USB) ont un test qui les rattrape ; liste des cas à ne jamais régresser ; le hook de fin de tour ne laisse pas passer une baisse | Chaque bogue corrigé a un test nommé dans la liste |
| QP5 | **Diagnostic et plantage** | Journal utile en cas de gel (complète B2c), rapport de plantage local (minidump, **jamais envoyé**), commande « préparer un dossier de problème » à joindre à la main | Un gel ou plantage produit un dossier lisible sans rien envoyer |
| QP6 | **Documentation et publication** | README exact par rapport à l'app, licences des polices et dépendances, notes de version, captures à jour, cohérence français/anglais des libellés | Chaque phrase de `README.md` / `README.fr.md` rattachée à une preuve ou corrigée |
| QP7 | **Audit du plan lui-même** | Doublons entre étapes, dépendances oubliées, étapes sans critère de réussite, surcharge de chantiers, chiffres périmés (taille de l'exe, nombre de tests) ; revue à chaque lot terminé | Liste d'incohérences ; plan corrigé et daté |

### Priorités et ordre des audits

Rappel (§ 5) : un chantier à la fois. Les 72 audits ne se font pas d'un coup ; on les range par urgence.

| Niveau | Audits | Pourquoi |
|---|---|---|
| **P1 · tout de suite** (défauts vécus, risque de perte de données ou de gel) | QU1, QX2, QX4, QF9, QF2, QF3, QF5, QS3, QS10, QS1, QP4, QP5, QP3 | Même famille que B1 et B2 ; protègent les fichiers de l'auteur ; QP3 (jeu d'essai) sert à tous les autres |
| **P2 · avant la distribution publique** | QS2, QS4, QS5, QS6, QS7, QS8, QS11, QS12, QF1, QF4, QF6, QF7, QF8, QA1, QA2, QA5, QA6, QD1, QD2, QD4, QD5, QU2, QU3, QU4, QP1, QP2, QP6 | Sécurité, robustesse, identité et premiers jugements de design avant d'ouvrir à d'autres utilisateurs |
| **P3 · en continu** | QC1 à QC8, QA3, QA4, QX1, QX3, QX5 à QX10, QD3, QD6 à QD12, QU5 à QU8, QS9, QP7 | Utiles mais sans urgence ; QD3 et QD2 se lisent ensemble ; QU5 attend de vrais testeurs |

Règles : (1) un audit **P1** est terminé quand son rapport est écrit **et** que chaque constat « bloquant » a une ligne dans le plan ;
(2) à chaque lot de corrections, on **relance le sous-ensemble de l'audit concerné** pour voir le constat disparaître ;
(3) les audits de **design** (QD) ne changent rien d'eux-mêmes : toute modification visible passe par un accord de l'auteur et un
`/snapshot` ; (4) l'identité Nothing (QD1) est **le critère** des autres audits de design : un écran « moderne » qui trahit
l'identité est un constat, pas une amélioration.

## 4 undecies. Audits complémentaires, second avis (25/11/2026)

Un second avis ajoute **53 audits** en 7 familles détaillées + 4 transversales. Même méthode que § 4 decies (lecture seule, rapport dans
`docs/audit/`, preuve par constat, outils installés avec accord). Total du plan : 72 + 53 = **125 audits**, d'où la règle de
priorité ci-dessous : on ne les fait pas tous d'un coup. Recoupements : QFIO complète QF2, QS3, QS9, QX7 ; QFS6 étend QX1 ; QRC complète
QF2, QF5 ; QWC approfondit L1, QF8, QF9 sans les refaire ; QFN prolonge QU1 ; QVR prolonge QD5, QD9.

### QFIO · Opérations sur les fichiers (priorité élevée)
Principe : **le résultat réel est comparé à ce que l'écran annonce** (nombre, taille, noms, destination, état final).

| Id | Audit | À vérifier |
|---|---|---|
| QFIO1 | Copie et déplacement | Fichiers existants, conflits de noms, dossiers imbriqués, déplacements entre volumes (copie + suppression) |
| QFIO2 | Renommage | Simple et par lot, caractères interdits, collisions, extension, noms identiques à la casse près |
| QFIO3 | Suppression et Corbeille | Fichier verrouillé, restauration, suppression partielle, état après annulation |
| QFIO4 | Métadonnées | Dates, attributs, ACL, flux alternatifs conservés ou perdus (liaison QS9) |
| QFIO5 | Cas NTFS | Liens durs, fichiers sparse, compression NTFS, dossiers sensibles à la casse |
| QFIO6 | Dossiers | Déplacé pendant l'exploration, parent supprimé, arborescence modifiée pendant une opération |
| QFIO7 | Conflits entre opérations | Deux opérations sur le même fichier, renommage pendant une copie, suppression pendant l'indexation |

**Rapport QFIO (26/11/2026) : `docs/audit/qfio-2026-11-26.md`. Constats reportés (non corrigés) :**
- **QFIO2-a · BLOQUANT** : renommer un fichier à nom finissant par espace ou point renomme un autre fichier (prouvé par essai, `MoveFileW` sans préfixe `\\?\` sous 248 caractères). À corriger avant S0 ; tester d'abord si `element()` (copie, déplacement, suppression), `corbeille::restaurer` et Ctrl+Z ont le même défaut.
- QFIO1-a · important : couper-coller vide le presse-papiers avant le succès.
- QFIO3-a · important : annonces de fin fondées sur le nombre demandé ; « corbeille » annoncé pour une suppression définitive (clé, réseau).
- QFIO4 à QFIO7 : non audités.

### QFS · Systèmes de fichiers et volumes (priorité élevée)
Principe : ne **jamais** supposer qu'un disque se comporte comme du NTFS (lien direct avec B1 : clés USB exFAT).

| Id | Audit | À vérifier |
|---|---|---|
| QFS1 | NTFS | Toutes les fonctions propres à NTFS |
| QFS2 | exFAT et FAT32 | Limites de taille (4 Go FAT32), métadonnées, permissions, supports amovibles |
| QFS3 | ReFS | Compatibilité, fonctions absentes, repli |
| QFS4 | SMB et NAS | Déconnexion, latence, permissions distantes, fichiers indisponibles |
| QFS5 | Volumes spéciaux | Lecteurs optiques, VHD/VHDX, volumes montés dans un dossier, lecteurs sans lettre |
| QFS6 | OneDrive et cloud | Placeholders, « en ligne seulement », synchronisation, conflits (étend QX1) |
| QFS7 | Volumes complexes | Volumes agrégés, stockage amovible, volumes chiffrés, capacité réelle |

**Rapport QFS (26/11/2026) : `docs/audit/qfs-2026-11-26.md`** (par lecture, non reproduit). Aucun bloquant. Reportés :
- QFS2-a · important : pas de contrôle de la limite de 4 Go de FAT32 avant copie ; le code Win32 223 n'a pas de message.
- QFS5-a · important : volumes sans lettre ou montés dans un dossier absents de CE PC.
- Mineurs : lecteur réseau déconnecté affiché à 0 octet ; système de fichiers jamais lu ; index et marques limités aux disques fixes.
- QFS3, QFS6, QFS7 : non audités.

### QUI · Interactions et états de l'interface (priorité élevée)
Doit inclure les **enchaînements rapides** : ouvrir un panneau, le fermer aussitôt, changer de dossier, lancer une commande pendant le rafraîchissement.

| Id | Audit | À vérifier |
|---|---|---|
| QUI1 | Focus | Perdu, déplacé ou faux après panneau, fenêtre fermée, changement de vue |
| QUI2 | États des composants | Actif, désactivé, survolé, sélectionné, en attente, en erreur |
| QUI3 | Fenêtres modales | Ouverture, fermeture, annulation, superposition, retour au bon élément |
| QUI4 | Double panneau | Sélections synchronisées, navigation indépendante, transfert d'un panneau à l'autre |
| QUI5 | Glisser-déposer | Zones de dépôt, retour visuel, copie ou déplacement, annulation |
| QUI6 | Souris et clavier | Cohérence : clic droit, double-clic, molette, raccourcis |
| QUI7 | États transitoires | Chargement, progression, rafraîchissement, données indisponibles, changement rapide de page |
| QUI8 | Transitions | Aucun élément bloqué, sélection fantôme, animation qui laisse un mauvais état |

### Rapport QUI (26/11/2026) — partiel

Rapport : `docs/audit/qui-2026-11-26.md`. QUI8-a (important, par lecture, non reproduit) : perte de capture en plein glissement,
le lasso et le panoramique de la galerie restent actifs (`WM_CAPTURECHANGED` ne traite que le terminal). QUI2-7 non audités.

### Rapports P1 restants (26/11/2026) — par lecture, non reproduits

Rapports : `docs/audit/qs-…`, `qf-…`, `qx-…`, `qu-qp-…` (tous du 26/11/2026). Constats importants :
QS1-a (exe élevé dans un dossier inscriptible par l'utilisateur : décision de conception) ; QS10-a (suppression définitive sans carte
nommant les fichiers) ; QX4-a (`QueryContextMenu`, `coquille.rs:109`, sur le fil d'interface : une extension Shell lente fige la
fenêtre ; vérifié) ; QX2-a (`is_dir` sur le NAS de sauvegarde, `app.rs:1790`, sur le fil d'interface ; vérifié) ; QP4-a (R52 et R53 sans
test dans `cargo test`) ; QP4-b (test instable : 1 échec sur 3 `cargo test`, nom non relevé) ; QP5-a (ni minidump, ni détection de gel,
ni « dossier de problème »). Mineurs et non audités : voir chaque rapport (QF9 : 183 `lock()` à confier à `rust-reviewer`).

### QVR · Rendu graphique Direct2D (priorité moyenne)
| Id | Audit | À vérifier |
|---|---|---|
| QVR1 | Rendu | Éléments manquants, artefacts, clignotements, mauvais rafraîchissements |
| QVR2 | Redimensionnement | Rapide, changement de résolution, déplacement entre écrans |
| QVR3 | États graphiques | Sélection, survol, focus, désactivation, superposition |
| QVR4 | Clipping et alignement | Texte coupé, icônes décalées, chevauchements |
| QVR5 | Animations | Continuité, interruptions, animations simultanées |
| QVR6 | Mémoire graphique | Ressources Direct2D/DirectWrite libérées, recréées, réutilisées ; **sur la durée**, pas seulement au démarrage |
| QVR7 | Comparaison visuelle | Captures comparées automatiquement à des références validées par l'auteur |

### QFN · Fonctionnalités en profondeur (priorité élevée)
Livrable : **une fiche par fonctionnalité** : objectif, entrées, sorties, dépendances, états, erreurs possibles, tests, limites connues
(dans `docs/audit/fonctions/`). Prolonge QU1.

| Id | Audit | À vérifier |
|---|---|---|
| QFN1 | Contrat fonctionnel | Ce qu'elle promet, ce qu'elle fait, ses limites |
| QFN2 | Cas limites | Entrées vides ou invalides, valeurs extrêmes, fichiers inhabituels |
| QFN3 | États internes | États possibles, transitions permises, états impossibles |
| QFN4 | Dépendances | Une fonction ne casse pas une autre |
| QFN5 | Résultats et retours | Résultat réel contre résultat annoncé |
| QFN6 | Fonctions incomplètes | Boutons non branchés, options inopérantes, paramètres ignorés |
| QFN7 | Paramètres | Chaque réglage change-t-il réellement le comportement ? |

### Rapport QFN (26/11/2026) — partiel

Rapport : `docs/audit/qfn-2026-11-26.md`. Contrôle QFN6/QFN7 par lecture : les réglages `volet_dense`, `regroupements`, `dispositions`
(suspects) sont bien câblés ; aucun défaut trouvé. QFN1-5 et les fiches par fonctionnalité **non faits**.

### QRC · Récupération et protection des données (priorité élevée)
Point clé : une opération interrompue ne laisse **jamais** croire qu'elle est terminée.

| Id | Audit | À vérifier |
|---|---|---|
| QRC1 | Après interruption | Fermeture brutale pendant une opération (complète QF5) |
| QRC2 | Fichiers temporaires | Orphelins, incomplets, jamais supprimés |
| QRC3 | Journaux | Journal conforme à l'opération réellement exécutée |
| QRC4 | Sauvegarde des réglages | Avant migration ou mise à jour |
| QRC5 | Restauration | Fichiers et réglages, dans les limites annoncées |
| QRC6 | État après échec | Aucun état incohérent après une opération partielle |
| QRC7 | Intégrité | Comparaison avant/après les opérations sensibles |

**Rapport QRC (26/11/2026) : `docs/audit/qrc-2026-11-26.md`** (par lecture, non reproduit). Aucun bloquant. Reportés :
- QRC4/6-a · important : une erreur de lecture de `reglages.toml` donne les défauts, qui écrasent le fichier au premier enregistrement.
- QRC4-b · important : pas de copie « dernier bon » ; `importer` sans copie de l'existant.
- Mineurs : `.tmp` orphelins jamais balayés ; `instantane.rs` et `terminal/historique.rs` hors `atomique::ecrire` ; erreur d'ajout à l'historique du terminal avalée.
- QRC1, QRC5, QRC7 : non audités (essai de copie interrompue à faire).

### QWC · Win32 et COM (priorité moyenne)
| Id | Audit | À vérifier |
|---|---|---|
| QWC1 | Cycle de vie COM | Initialisation, STA/MTA, libération, réutilisation des interfaces |
| QWC2 | Cycle de vie des fenêtres | Création, destruction, messages tardifs, HWND invalides |
| QWC3 | Messages Windows | Ordre, réentrance, messages différés, messages après destruction |
| QWC4 | Ressources | HDC, HANDLE, COM, objets graphiques, minuteries |
| QWC5 | Intégration Shell | `IFileOperation`, `IContextMenu`, `ShellExecute`, extensions tierces |
| QWC6 | Notifications Windows | `WM_DEVICECHANGE`, veille/reprise, changement d'affichage, fin de session |

### Audits transversaux (priorité moyenne à basse)
Regroupent des points déjà abordés dans QC, QA, QS, QP : ils ne comptent pas comme doublons, ils les relient.

| Id | Audit | Objectif |
|---|---|---|
| QDA | Données | Cohérence index / fichiers réels / réglages / mémoire |
| QLO | Localisation | Français, anglais, unités, dates, textes selon la langue Windows |
| QIN | Intégration Windows | Associations, raccourcis, menus contextuels, démarrage, désinstallation, dialogue avec l'Explorateur |
| QOB | Observabilité | Journaux, erreurs, diagnostics, rapports utiles **sans données personnelles** |

### Priorités de ce second avis
| Niveau | Audits |
|---|---|
| **P1** | QFIO1–7 · QFS1, QFS2, QFS4, QFS6 · QUI1, QUI3, QUI4, QUI7 · QFN1–7 · QRC1, QRC2, QRC6, QRC7 |
| **P2** (avant distribution publique) | QVR1–7 · QWC1–6 · QFS3, QFS5, QFS7 · QRC3–5 · QDA · QIN |
| **P3** (en continu) | QLO · QOB · QUI2, QUI5, QUI6, QUI8 |

Garde-fou : avec 125 audits, le risque est un chantier permanent. **Un seul audit P1 en cours à la fois**, rapport écrit, constats
« bloquants » reportés au plan, puis on passe au suivant. Les QFIO et QRC partagent le jeu d'essai QP3 et l'ordre d'exécution :
QP3 → QFIO → QRC → QFS → QFN → QUI.

## 5. Risques et garde-fous

- **Taille de l'exe** : 5 302 272 o pour 5 500 000 (marge ≈ 197 Ko). Les courbes n'ajoutent que du code ; mesurer après S0 et S1.
- **Mémoire du résident** : le relevé horaire ne garde rien en mémoire entre deux mesures ; mesurer avant / après S2.
- **Suppression** : les règles automatiques n'ont **aucun** chemin libre : listes fermées et gardes revérifiées au dernier moment. Les outils
  administrateur (page OUTILS : DISM, points de restauration, vhdx) **ne sont jamais automatiques** (UAC et conséquences).
- **« Installateur déjà installé »** : la correspondance nom / éditeur / version est une heuristique ; en cas de doute, la ligne est
  proposée mais **non cochée**, avec la raison affichée.
- **Doublons** : jamais sur des dossiers système ni des dossiers de programmes ; confirmation par SHA-256 complet (déjà fait).
- **Contrat SpaceNotch / Hub** : toute nouvelle notification touche un autre dépôt ; `docs/ecosystem/protocol.md` d'abord, accord de l'auteur avant de coder.
- **Souris** : jamais simulée ; clics et molette de la vue d'ensemble vont dans la liste de rodage de l'auteur.
- **Cohérence du produit** (avis du 23/11) : SpaceFiles ne devient pas un assemblage de petits logiciels. Chaque fonction doit
  renforcer l'explorateur (la santé aide à libérer du stockage, le terminal aide aux opérations sur les fichiers, les convertisseurs
  travaillent sur la sélection, la palette rend tout découvrable), et **aucune ne dégrade la rapidité, la simplicité ou la fiabilité
  de l'explorateur principal** : les bancs de l'étape O5 le vérifient avant chaque lot.
- **Charge de maintenance** : 59 idées + 3 audits + installeur + convertisseurs dépassent ce qu'un projet personnel finit d'un coup ;
  on n'ouvre qu'**un chantier à la fois**, dans l'ordre du § 7.

## 6. Questions encore ouvertes (à trancher avant l'étape concernée)

Propositions mises à jour après l'avis extérieur ; **elles restent des propositions tant que l'auteur ne les a pas validées**.

1. S1 : le disque affiche-t-il **un lecteur à la fois avec un sélecteur, plus une synthèse de tous les volumes dans les tuiles** (proposé) ou tous les lecteurs côte à côte ?
2. S3 : seuil par défaut des Téléchargements anciens (proposé : **60 jours**, règle **désactivée** jusqu'à validation) et des installateurs (proposé : **14 jours**, proposition seulement, jamais de suppression automatique).
3. S3 : doublons (**proposition initiale « le plus ancien » retirée**) : quel critère propose l'exemplaire à garder (dossier le plus « rangé », chemin le plus court, plus récent) ? Dans tous les cas l'utilisateur valide et la raison est affichée.
4. S4 : l'inactivité est **un déclencheur d'aperçu seulement, jamais de suppression** (jamais en jeu plein écran) : à confirmer.
5. S0/S2 (nouveau) : quand le résident est fermé, désactivé ou que Windows dort des heures, l'historique **affiche un trou** sans inventer de mesure : à confirmer.
6. B1d (nouveau) : un disque amovible est-il **indexé** (recherche, palette) ? Proposé : non par défaut, indexé seulement à la demande, poignée fermée au retrait.
7. B2 (nouveau) : le délai avant le message « ouverture en cours… » d'un fichier lent (proposé : 3 s) et le seuil du chien de garde (proposé : interface sans réponse pendant 2 s → ligne au journal).
8. Catalogue d'audits (nouveau) : valider les **niveaux P1/P2/P3** du § 4 decies et le principe « l'identité Nothing (QD1) est le critère des audits de design ».
9. QU5 (nouveau) : qui sont les 5 testeurs, et accepte-t-on qu'ils testent avant la distribution publique ?
10. Second avis : **décidé le 25/11/2026 : on garde les 125 audits** (§ 4 decies + § 4 undecies), un P1 à la fois ; l'ordre QP3 → QFIO → QRC → QFS → QFN → QUI reste à confirmer.

## 7. Ordre de travail recommandé (après l'avis extérieur)

1. **Stabilisation** de l'existant : **B2 (gel à l'ouverture d'un `.ipt`) puis B1 (clés USB)** en premier, car ce sont des
   défauts vécus à l'usage (§ 4 nonies) ; ensuite **audit L0 → L6** ; relire `AUDIT.md` (ce qui reste ouvert), vérifier
   terminal, nettoyage et tubes entre processus. Ces deux bogues passent **avant** O0 et S0 : on ne construit pas de
   nouvelles pages sur une base qui gèle.
2. **O0** : chiffres de départ datés (avant tout nouvel échantillonneur).
2 bis. **Audits P1** du catalogue (§ 4 decies : QU1, QX2, QX4, QF9, QF2, QF3, QF5, QS3, QS10, QS1, QP4, QP5, QP3), en lecture seule, **avant S0** ;
   les audits P2 avant la distribution publique ; les P3 en continu. Second avis (§ 4 undecies) : ses P1 (QFIO, QFS, QUI, QFN, QRC)
   rejoignent cette étape, dans l'ordre QP3 → QFIO → QRC → QFS → QFN → QUI, un seul à la fois.
3. **S0 → S5** : Santé du PC.
4. **O1 → O5** : optimisation sur chiffres.
5. **A0 → A5, puis F0 → F4** : accessibilité et facilité d'accès.
6. **I0 → I5** : installeur (le choix de l'outil en I1 reste à l'auteur ; avis extérieur : Inno Setup).
7. **Idées N** de niveau 1, puis 2, une par une ; le niveau 3 seulement après décision de l'auteur.
8. **Convertisseurs C0 → C6**, une famille à la fois, après la stabilisation et la distribution.

Priorité absolue (avis extérieur, partagée) : **Santé du PC + accessibilité + stabilisation**.
Ce nouvel ordre remplace « S0 → S1 → S3 → S4 → S2 → S5 » seulement pour la place d'O0 ; l'ordre interne de la feuille S reste celui du § 4.

## Correctifs des audits P1 (26/11/2026) : état

Commits locaux : lot A `3f6c6b6`, lots B+C `f325192`, lot D `dda5c41`, lot E `3dc49da` (1431 tests, 0 échec). Réaudit :
`docs/audit/reverification-2026-11-26.md` (statut de chaque défaut ancien, constats N1 à N12).
- Corrigés : QFIO1-a, 2-a, 2-b, 3-a, 3-b ; QRC4/6-a, 4-b, 2-a, 1/6-b, 3-a ; QFS2-a, 2-b, 4-a, 5-a ; QUI8-a ; QX2, QX4-a (partiel) ;
  QS3-a, QS10-a/b, QS1-b ; QP5-a (dossier de problème, détection de gel) ; N1, N2, N3, N5, N6, N7-a, N10.
- Ouverts : QS1-a (décision de l'auteur), QS1-c (recherche par nom de git/wt/powershell), minidump (QP5-a c), QU1-a (filtre sans zone de
  saisie), QUI1-a, QF2-a/b, QFS1/5, N3 bis, N4, N7-b, N8, N9, N12, perf R52/R53 non mesurée par les tests.
- Exe installé : 5,39 Mo (budget accepté 3,70 Mo) : à examiner.

## Lots F à L et audits du 26/11/2026 : état

Commits locaux : F `3294ff2`, G `02577fd`, H `94424d6`, I `681b3c5`, J `844a99d`, K `205000c`, L `43fe338` (1466 tests, 0 échec, 16 ignorés).
Rapports d'audit : `qfio-suite`, `qui-suite`, `qfs-suite`, `zones-restantes`, `rendu-menus`, `qfn-suite`, `qfn-suite2` (docs/audit/) et 13 fiches dans `docs/audit/fonctions/`.
- Corrigés (lots I à L, tests unitaires, rien vu à l'écran) : QRC1-a, QFIO6-a, QRC5-a, QFIO5-a (sauf ACL, sparse, compression), QUI4-a, QUI3-a, ZR-01, ZR-02, ZR-03,
  QFS6-a, QFS6-b, QFN1-a, QFN2-a, QFN5-a, QFN5-b, QFN5-d/e, QFN8-a, QFN8-b, QFN8-c.
- Ouverts : QUI6-a (UI Automation : palette, menus, conflits, volet, onglets, terminal absents), tous les mineurs des rapports, QFN8-d (ordre Temp / Corbeille),
  QS1-c, QUI1-a, rendu réel/DPI, ReFS/BitLocker/disque plein/coupure réseau, terminal (VT, rendu), aperçu de fichiers corrompus/énormes.
- Exe installé après le lot L : 5 358 080 octets (budget 5,5 Mo).

### Lots M à P (mineurs, 26/11/2026) : état

Commits locaux : M `3bc4122` (1472 tests), N `60baf4a` (1479), O `e02e4b2` (1488), P `3634f8d` (1496 tests, 0 échec, 16 ignorés). Exe installé : 5 438 464 octets (budget 5,5 Mo, marge 61 Ko).
Tests unitaires seulement : rien n'a été vu à l'écran ni à la souris.
- Corrigés : QRC5-b, QFIO5-c, QFS2-c, QFS7-a (en partie), QX2-a, QFIO8-a (en partie), QFS6-c, QFN3-a, QFN5-c/g/h/i, QFN4-a (en partie), QUI1-a, QUI2-a/b, QUI3-b/c/d/e, QUI4-b, QUI5-a,
  QUI6-a (libellé)/b/c, QUI7-a, ZR-04 (lectures)/05/07/09/10/11 (coût)/12, QFN2-b/c/d, QFN8-d, f à q.
- Non corrigés, avec raison : QFIO1-b (pas de remède sûr), QFIO4-a (comportement Windows), QFIO5-b, QFIO6-b, QFS7-b (matériel), ZR-08 (`Filtre::lire/accepte` : zone de saisie à concevoir),
  ZR-06 (double construction COM), ZR-04 (mutations `create_dir`/`remove_dir`), ZR-11 (fusion entre processus), liens physiques comptés comme doublons, `cmp_texte` décroissant (valeurs vides en tête).
- Toujours ouverts : QUI6-a (UI Automation), ACL/sparse/compression NTFS au repli inter-volumes, rendu réel/DPI, ReFS/BitLocker/disque plein/coupure réseau, terminal (VT, rendu).
- Test instable : `eco::progression::tests::cible_non_fiable_connexions_bornees` a échoué une fois sous charge (délais réels), puis réussi.

## Lot S1 : état au 27/11/2026

- Audit : `docs/audit/s1-zones-lues-a-moitie-2026-11-27.md` (22 constats : 2 importants, 20 mineurs).
- Corrigés : tous. Importants S1-01 (reprise d'une migration partielle) et S1-02 (note de lot conservée). Mineurs S1-03 à
  S1-23 en deux lots (données ; Win32) puis relecture `rust-reviewer` (2 importants et 7 mineurs trouvés dans les
  corrections, corrigés : fusion si le dossier final existe déjà, reprise limitée aux chemins en échec et plafonnée à 3).
- Limite : S1-23 journalise et tient un drapeau `surveille` que rien n'affiche encore dans l'interface.
- 1529 tests réussis, 16 ignorés ; build release OK. Aucun plantage réel ni course à deux processus essayés.

## Lot S2 : état au 28/11/2026

- Audit : `docs/audit/s2-win32-et-donnees-2026-11-27.md` (15 constats S2-01 à S2-15). Importants corrigés : S2-01 (la rotation
  du journal écrasait l'archive : `operations.ancien.csv`, en-tête réécrit) et S2-02 (aucune trace d'un plantage natif :
  `SetUnhandledExceptionFilter` écrit une ligne `ERREUR plantage exception native`).
- Corrigés aussi : garde COM `GardeCom` (CoUninitialize équilibré), `SetSite(None)` des gestionnaires d'aperçu, `EndDraw` sur
  tous les chemins, écriture du journal attendue à la fin de session, `WM_DISPLAYCHANGE`, épingles du terminal atomiques.
- Relecture `rust-reviewer` : S2-06 ne marchait pas (la désinscription à `DBT_DEVICEQUERYREMOVE` empêchait de recevoir
  `QUERYREMOVEFAILED`) : on ne ferme plus que la poignée, l'inscription reste jusqu'au retrait fait ou refusé. Mineurs corrigés :
  `SetSite` sur l'abandon d'aperçu, `GardeCom` non `Send`, `decalage_exe=hors` pour une DLL.
- Ouverts : S2-07 (éjection sous boucle modale : refuser ou différer, choix de l'auteur), S2-08 (`ShutdownBlockReasonCreate`),
  S2-04 non touché ; limite connue du filtre de plantage : `CreateFileW` alloue, un débordement de pile ou un tas corrompu peut
  empêcher la ligne.
- 1532 tests réussis, 16 ignorés ; build release OK ; exe 5,2 Mo. Rien d'essayé en vrai (plantage, clé USB, arrêt, DPI).

## Lot S3 : compatibilité et formats (28/11/2026, commit 0f94925)

- Fait : manifeste `longPathAware` (S3-01), chemins à espace ou point final et chemins longs via `chemin_sur`, « Couper » refusé vide le presse-papiers, pliage NFD et ligatures du filtre et de la palette, tranche « DANS LE FUTUR », dernier bon des réglages sans copies abîmées en double. 1552 tests.
- Limite S2-07 : l'éjection d'un disque peut encore échouer sous modale (la surveillance garde un handle).
- Reporté : S3-02. Non touchés : S3-05, S3-08, S3-11.
- À essayer par l'auteur : `ShellExecuteW` avec un chemin `\?\` (repli possible : `ShellExecuteExW` + `SEE_MASK_IDLIST`) ; LongPathsEnabled à 1 ; dossier à espace final ; Couper refusé puis Ctrl+V.

## Lot S4 : écosystème et système (28/11/2026)

- Fait : installeur qui vérifie l'exe avant de rien détruire (QIN-01), blocage d'arrêt de Windows pendant une opération de fichiers (QC6-01 : `ShutdownBlockReasonCreate` sur le fil d'interface, `WM_QUERYENDSESSION` répond non sauf arrêt critique), racine de lecteur du verbe `"%1"` (QIN-02), installeur limité à la session et à l'utilisateur (QIN-03, 1re moitié), manifeste retiré par le désinstalleur (QIN-04), registre relu avec la bonne taille (QIN-05), échec des rapports de plantage annoncé en barre d'état (QC7-02). 1557 tests ; exe +1 536 octets.
- Décisions QA1 de l'auteur (version avec repli v1, `kind` inconnu ignoré, tube dérivé du SID, manifeste avec pid et horodatage, `shared.json` par fusion de clé et écriture atomique) : écrites dans `docs/ecosystem/protocol.md`, **aucun code encore, des deux côtés**.
- Non faits : QC6-02 (verrouillage, RDP), QC6-03 (sans échec, Bureau à distance, disque lent), QC7-01 (profil itinérant, OneDrive), QC7-03, seconde moitié de QIN-03 (verbes morts).
- À essayer par l'auteur : arrêt de Windows pendant une grosse copie (écran « empêche l'arrêt », option arrêter quand même) ; double-clic sur un lecteur via le verbe dossier ; `installer.ps1` sans build.

### Lot S4 bis : QC6-02, QC6-03, QC7-01, QC7-03, fin de QIN-03 (28/11/2026)

- QC6-02 : `src/session_windows.rs` (WTS, deux drapeaux verrouillée/déconnectée) ; surveillance, mesure des états et clignement de Pixel suspendus pendant le verrouillage, reprise (relecture des seuls dossiers et de Ce PC) au déverrouillage ; une copie en cours n'est jamais interrompue. QC6-03 : animations coupées en session distante.
- QC7-03 et QIN-03 : `defaut::reparer_pointages` repointe, au lancement, la valeur Run `SpaceFilesWinE` et les verbes `Folder`/`Directory`/`Drive` **déjà présents**, seulement vers l'exe de `%LOCALAPPDATA%\Programs\SpaceFiles\` ; journal et annonce ; rien n'est créé.
- QC7-01 : essai du résident sous un faux profil `Élève Test (1)` (APPDATA/LOCALAPPDATA redirigés, tube d'essai) : vivant, journal et manifeste écrits dans le faux profil, aucune donnée réelle modifiée.
- Relecture `rust-reviewer` : 4 importants corrigés (relecture limitée aux dossiers, LOCK/UNLOCK/LOCK sous modale, relecture de `SM_REMOTESESSION` sur les 4 codes, exe installé strict), mineurs 8, 9, 10 corrigés. 1571 tests, exe 5 495 296 octets.
- Limites laissées : état de session non lu à l'inscription ; pas de nouvel essai si l'inscription WTS échoue ; une modale ouverte pendant tout le verrouillage ne suspend rien.
- À essayer par l'auteur : verrouiller/déverrouiller avec un dossier modifié pendant la pause ; session Bureau à distance (animations coupées) puis retour console ; lancer une copie hors dossier d'installation et vérifier que Win+E ne bouge pas.
- Plan QA1 : `docs/ecosystem/plan-qa1.md`, décisions de l'auteur du 28/11 notées en fin de fichier ; code non écrit.


### Lot S5 : build, distribution, licences (28/11/2026)

- Rapport : `docs/audit/s5-build-distribution-licences-2026-11-28.md` ; commit `abf8b30` ; 1572 tests ok, 0 échec, 16 ignorés (relus).
- S5-01 : manifeste `longPathAware` désormais intégré aussi en GNU (objet COFF `.rsrc` écrit par `build.rs`, sans dépendance ; exe 5 495 808 octets, budget 5,5 Mo tenu). Effet de bord : la corbeille échoue pour un chemin de 260 caractères ou plus ; décision de l'auteur : refus propre, fichier intact (`CORBEILLE IMPOSSIBLE : CHEMIN DE 260 CARACTERES OU PLUS`).
- S5-02 : `.cargo/config.toml` (`--no-insert-timestamp`) ; 0 octet d'écart entre deux builds successifs ; comparaison à froid avec deux dossiers cibles non refaite.
- S5-03 et S5-04 : `deny.toml`, `license = "MIT"`, `THIRD-PARTY.md`, licences copiées/retirées par `installer.ps1` et `desinstaller.ps1`.
- Limites : dossier court contenant des fichiers longs non détecté pour la corbeille ; message de refus non vu à l'écran ; `cargo deny` non relancé après `license = "MIT"` ; signature, SmartScreen, mise à jour : décisions de l'auteur (D-13 et suivantes).
- À essayer par l'auteur : ouvrir, lister et copier un chemin de plus de 259 caractères ; mettre à la corbeille un fichier de 260 caractères ou plus (refus attendu, fichier intact) ; vérifier les licences dans `%LOCALAPPDATA%\Programs\SpaceFiles` ; Win+E et verbes de dossier inchangés.

### Lot S6 : rendu (28/11/2026)

- Rapport : `docs/audit/s6-rendu-2026-11-28.md` (17 constats, par lecture seulement : rien vu à l'écran ni mesuré) ; 1579 tests ok, 0 échec, 16 ignorés (relus).
- Corrigés : échec du dessin plus silencieux (journal AVERT, fond plein, reprise à 250 ms, cible perdue reprise aussi), vignette perdue si `CreateBitmap` échoue, vidage total des vignettes remplacé par une éviction partielle. Relecture `rust-reviewer` : 3 importants et 4 mineurs corrigés.
- En attente : repeinture plein écran à chaque image (S6-05, à mesurer à 60 et 240 Hz), remplacement complet du rendu au changement d'échelle de texte (S6-04), recréation au changement de DPI (S6-06), cache de largeurs (S6-09), états vides de Miller (S6-16), fidélité à la maquette v6 pixel par pixel.
- Lot 2 (commit `dbbbf46`, 1584 tests ok) : cache de largeurs de texte, chargeur de polices retiré en cas d'échec, replis de police journalisés, galerie distingue aperçu illisible, reflets à clé stable, synchro d'écran arrêtée à la réduction ; mesure : 60 Hz sans image dépassée, 240 Hz non mesuré. Restent S6-04 et S6-06 (accord de l'auteur), Miller, S6-18/20/22/23/26-30.
- Lot 3 (28/11, 1605 tests ok) : S6-04 et S6-06 (commit `53cdd52`) ; états de chargement et d'erreur de Miller, Contraste élevé (S6-18), aperçu indisponible (S6-20), interruptions d'animation (S6-23), sortie du second panneau, écarts à la maquette inscrits dans `cadrage-maquette-v6.md` (S6-22, 26, 27, 28), nettoyage (S6-29, 30), 12 constats de relecture. S6-05 et S6-11 : décision documentée (60 Hz sans image dépassée ; 240 Hz à essayer par l'auteur). Rapport : `docs/audit/s6-rendu-2026-11-28.md`.
- À essayer par l'auteur : défiler un dossier de plus de 500 images (pas de clignotement de la grille) ; déplacer la fenêtre entre deux écrans de DPI différents ; mise en veille et réveil avec la fenêtre ouverte ; changer l'échelle de texte de Windows ; verrouiller/déverrouiller ; observer à 240 Hz si l'écran le permet.

## Lot S7 (28/11/2026) : design et textes

Commit f338b97. Rapport : `docs/audit/s7-design-et-textes-2026-11-28.md` (19 constats, corrections, restes). 1622 tests, build sans avertissement, essai d'installation 64 vérifications sans écart. À vérifier par l'auteur : accents (Doto, Segoe UI Variable), thème clair, Contraste élevé réel, messages d'erreur dans la barre d'état, Paramètres > Applications > Désinstaller, commande administrateur LocalDumps, Échap des modales, 100 % et 200 %.

## Lot S9 (28/11/2026) : architecture, compatibilité, matériel

Rapport : `docs/audit/s9-architecture-2026-11-28.md`. 8 `unwrap` de production supprimés, test `decoder_url` ajouté : 1623 tests, build sans avertissement. Exe mesuré 5 537 792 o (budget 5,5 Mo dépassé) : budget relevé à 5,7 Mo par l'auteur, valeur à confirmer. Refonte de `procedure.rs` retenue (plan court à valider avant le code). Démarrage, mémoire et défilement non remesurés. Windows 10 et matériel autre que le poste de l'auteur : sans essai.

## Lot S8 (28/11/2026) : positionnement

Rapport : `docs/audit/s8-positionnement-2026-11-28.md` (recherches web ; xplorer² non établi). Décisions de l'auteur : **adopter** (plan court avant code) onglets cherchables dans la palette et dossiers fréquents ; **étudier sans coder** arborescence latérale, panneaux indépendants, jeton `[X+]`, menu contextuel réglable, comparaison xplorer², interface en anglais ; **refus maintenus** pour le reste ; **refus rouverts** : macros et scripts, mise à jour automatique.

## RESTE À FAIRE (consolidé le 28/11/2026, après les lots S1 à S9)

Marques : **VU** (vérifié dans le code ou les fichiers ce jour), **REPRIS** (ligne de suivi d'un lot, non revérifiée). Les lots S1 à S9 sont clos ; ce qui suit est tout ce qui n'est pas fini. Un seul chantier à la fois (§ 5).

### A. Feuille de route d'origine (§ 4 et § 7), jamais commencée (VU : pas de `src/sante/`, pas de `espace-historique.bin`, pas de convertisseur dans `src/`)

1. **S0 Échantillonneur** (anneau de 60 points : CPU, mémoire, disque, réseau) : seul `src/diagnostic.rs` lit `GetSystemTimes` ; le module d'échantillonnage n'existe pas.
2. **S1 Vue d'ensemble** (page 0 : cinq tuiles à mini-courbe), **S2 historique de l'espace libre** (relevé horaire, GUID de volume, trous affichés), **S3 règles de nettoyage** (installateurs, Téléchargements anciens, doublons, caches), **S4 déclencheurs** (seuil, planning, « Tout nettoyer »), **S5 intégration** (notification vers SpaceNotch : contrat à mettre à jour d'abord).
   Ne pas confondre avec les lots d'audit S1 à S9, qui portent les mêmes numéros. La page ESPACE actuelle (analyse, nettoyage, programmes, rapport, OUTILS) existe déjà ; les étapes ci-dessus sont les ajouts prévus par la feuille « Santé du PC ».
3. **O0 → O5** optimisation sur chiffres (O0 : chiffres de départ datés ; O5 : script de bancs unique avant les commits). **A0 → A5** accessibilité (dont A5 : table des raccourcis générée par test) et **F0 → F4** facilité d'accès. **I0 → I5** installeur (choix de l'outil en I1 à l'auteur ; `installer.ps1` sert en attendant). **Idées N** niveau 1 puis 2. **Convertisseurs C0 → C6** (ffmpeg : rien dans le code, plan SHA-256 et accord explicite valides).
   État exact de chaque sous-étape O/A/F/I : REPRIS, non revérifié ligne à ligne ; à contrôler en ouvrant l'étape.

### B. Chantiers décidés par les audits (un plan court validé avant tout code)

1. **Refonte de `src/fenetre/procedure.rs`** : **FAITE le 30/11/2026** (lots 1 à 6, déplacement pur, 2 781 → 306 lignes, commits 29e3bb3 à 2ddd011 ; plan dans `docs/plan-refonte-procedure.md`). Restent, à part : découper `bras_keydown` et résoudre la relecture de `f` après des appels réentrants (`docs/IDEES.md`). L'ordre de la suite est dans `docs/ORDRE-SUITE.md` (01/12/2026). Refontes 3 (`rendu.rs`), 4 (`app.rs`), 5 (`palette.rs`, `mouvement.rs`) : non retenues pour l'instant.
2. **QA1** : contrat Eco, décisions écrites dans `docs/ecosystem/protocol.md`, **code à écrire des deux côtés** (SpaceFiles et SpaceNotch/Hub) ; plan commun dans `docs/ecosystem/plan-qa1.md` à valider avant tout code.
3. **QUI6-a** : UI Automation (palette, menus, conflits, volet, onglets, terminal absents de l'arbre d'accessibilité) ; ne pas lancer en même temps que la refonte de `rendu.rs`.
4. **Idées adoptées en S8** : onglets cherchables dans la palette, dossiers fréquents. **Études chiffrées demandées** : arborescence latérale, panneaux indépendants, jeton `[X+]`, menu contextuel réglable, comparaison xplorer², interface anglaise ; **instruction à ouvrir** : macros et scripts, mise à jour automatique.

### C. Défauts connus laissés ouverts

- S1 : `PLAN-AUDITS-SUITE.md` dit « 20 mineurs laissés en attente de choix » alors que le lot S1 ci-dessus dit « Corrigés : tous » (S1-03 à S1-23) : **incohérence VUE, non tranchée** ; à relire dans `docs/audit/s1-zones-lues-a-moitie-2026-11-27.md` avant de cocher quoi que ce soit. S1-23 : drapeau `surveille` que rien n'affiche.
- S2 : S2-07 (éjection d'un disque sous boucle modale : la surveillance garde un handle), S2-04 non touché ; limite du filtre de plantage (débordement de pile).
- S3 : S3-02 (surrogate isolé, reporté), S3-05 (fichiers virtuels du presse-papiers), S3-08 (fuseau de `numero_jour`), S3-11 (locale en dur).
- S4/S5 : corbeille d'un dossier court contenant des fichiers longs non détecté ; `cargo deny` non relancé après `license = "MIT"` ; comparaison de build à froid avec deux dossiers cibles non refaite ; signature, SmartScreen, mise à jour : décisions D-13 et suivantes.
- S6 : S6-05 et S6-11 (240 Hz à essayer), S6-09, fidélité pixel par pixel à la maquette v6 ; rien du rendu n'a été vu à l'œil.
- S7 : espacement migré en partie vers les jetons ; Contraste élevé et rendu des accents non vus à l'écran.
- Anciens ouverts : QS1-a (décision), QS1-c (recherche par nom de git/wt/powershell), minidump (QP5-a c), QF2-a/b, QFS1/5, N3 bis, N4, N7-b, N8, N9, N12, QFIO1-b, QFIO4-a, QFIO5-b, QFIO6-b, QFS7-b, ZR-04 (mutations), ZR-11, liens physiques comptés comme doublons, `cmp_texte` décroissant, ACL/sparse/compression NTFS au repli entre volumes, aperçu de fichiers corrompus ou énormes.
- Test instable : `eco::progression::tests::cible_non_fiable_connexions_bornees` (délais réels, échoue parfois sous charge).
- QRC1, QRC5, QRC7 : listés « non audités » au § 4 undecies (ligne 651) ; leurs correctifs QRC1-a et QRC5-a/b sont faits, l'audit complet reste à confirmer.

### D. Budgets (S9-04, S9-05)

Exe : 5 537 792 o mesurés, budget **5,7 Mo à confirmer par l'auteur** (ou chasse aux octets). **Non remesurés** : démarrage à chaud (p95 574 ms contre 400 ms ; 920 ms à froid), mémoire de la fenêtre (82,13 Mo contre 80 Mo), working set du résident (16 Mo), défilement (p95 4,17 ms à 240 Hz), latence geste → effet (100 ms). À faire : lancer le script de bancs (O5) sur le poste de l'auteur.

### E. Questions ouvertes du § 6, toutes encore sans réponse écrite (REPRIS)

1 sélecteur de lecteur ou lecteurs côte à côte ; 2 seuils des Téléchargements anciens (60 j) et installateurs (14 j) ; 3 critère de l'exemplaire à garder pour les doublons ; 4 inactivité = aperçu seulement ; 5 trou affiché dans l'historique ; 6 indexation des disques amovibles ; 7 délais « ouverture en cours » (3 s) et chien de garde (2 s) ; 8 niveaux P1/P2/P3 ; 9 les 5 testeurs (QU5) ; 10 ordre QP3 → QFIO → QRC → QFS → QFN → QUI. Plus : valeur du budget d'exe, Windows 10 visé ou non, refontes 3 à 5.

### F. Vérifications à faire par l'auteur (souris, matériel, systèmes ; jamais faites par l'agent)

- **Clé USB et disques** : insérer, ouvrir un onglet, lancer une copie, éjecter ; refuser le retrait ; installer sur un autre volume.
- **Session** : arrêt de Windows pendant une grosse copie (écran « empêche l'arrêt ») ; verrouiller/déverrouiller avec un dossier modifié ; Bureau à distance puis retour console ; veille et réveil fenêtre ouverte.
- **Chemins** : ouvrir, lister, copier un chemin de plus de 259 caractères ; `ShellExecuteW` avec `\\?\` (repli `ShellExecuteExW` + `SEE_MASK_IDLIST`) ; `LongPathsEnabled` à 1 ; dossier à espace final ; Couper refusé puis Ctrl+V ; corbeille d'un fichier de 260 caractères ou plus (refus attendu).
- **Écran** : deux écrans à DPI différents ; 100 % et 200 % ; échelle de texte de Windows ; 240 Hz ; défilement de plus de 500 images ; thème clair ; Contraste élevé ; accents des capitales (Doto, Segoe UI Variable) ; messages d'erreur dans la barre d'état.
- **Installation** : `installer.ps1` sans build ; licences dans `%LOCALAPPDATA%\Programs\SpaceFiles` ; Paramètres > Applications > Désinstaller ; commande administrateur LocalDumps ; Win+E et verbes de dossier inchangés ; lancement hors dossier d'installation.
- **Souris (liste de rodage F1 de `docs/ORDRE.md`)** : clic, double-clic, lasso, glisser-déposer, menus, onglets, deuxième écran.
- **Machines** : Windows 10 et Windows 11 22H2/23H2 (aucun essai) ; disque mécanique, 4 Go de RAM, GPU sans Direct2D matériel, écran 4K ; disque plein, coupure réseau, ReFS, BitLocker.

### G. Ordre proposé pour la suite (à valider par l'auteur)

1. Confirmer le budget d'exe et lancer les bancs O5 (D) : rien d'autre ne se juge sans chiffres.
2. Trancher la refonte de `procedure.rs` (B1) : « oui » lance le lot 1, un lot à la fois.
3. Répondre aux questions du § 6 (E) qui bloquent la feuille S0 à S5 (1, 2, 3, 6).
4. Puis la feuille de route d'origine dans l'ordre du § 7 : S0, S1 (Vue d'ensemble), S3, S4, S2, S5.
5. QA1 et QUI6-a seulement après un plan court validé, un à la fois.

### Décisions de l'auteur du 28/11/2026 (réponses aux questions du « Reste à faire »)

- **Budget d'exe : 5,7 Mo confirmé** (5 700 000 o).
- **Refonte de `procedure.rs` : lot 1 lancé** (messages internes postés, déplacement pur, plan dans `docs/plan-refonte-procedure.md`).
- § 6 Q1 : un lecteur à la fois avec sélecteur, synthèse de tous les volumes dans les tuiles.
- § 6 Q2 : Téléchargements anciens 60 jours (règle désactivée au départ), installateurs 14 jours (proposition seulement).
- § 6 Q3 : l'exemplaire proposé est celui du dossier le plus « rangé », raison affichée, validation obligatoire.
- § 6 Q6 : disque amovible non indexé par défaut, indexé à la demande, poignée fermée au retrait.
