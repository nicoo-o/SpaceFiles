# Plan d'implémentation des décisions QA1 (28/11/2026)

Plan rédigé en lecture seule par un agent Plan, lu et enregistré le 28/11/2026. **État au 12/12/2026 : étapes 1, 2, 3a, 3b, 5a (lecteur
SpaceFiles) et 5b faites côté SpaceFiles (étape 14, lot A) ; reste le tube (4a, 4b, lot B) et tout le côté SpaceNotch/Hub.** Les décisions
sont dans `protocol.md` (« Décisions du 28/11/2026 »). SF = SpaceFiles (ce dépôt), SN = SpaceNotch + Hub
(`..\dynamic iland windows\src\`, lecture seule pour moi). Tailles : S < 100 lignes, M 100 à 300, L > 300.
Numéros de ligne indicatifs (à une dizaine près). Non lus en détail par l'agent : `EcoSharedWriter.cs`,
`EcoManifestParser.cs`, `PipeServerVerifier.cs`, scripts de packaging SN.

## 0. Principe N / N−1

Rien n'est émis avant que tous les lecteurs le tolèrent : (1) contrat ; (2) lecteurs tolérants dans les deux dépôts ;
(3) émetteurs ; (4) retrait de l'ancien nom du tube, livraison ultérieure hors QA1.

Défaut actuel qui impose cet ordre : un `hello` avec `protocol` > 1 coupe tout envoi (`controler_hello`,
`src/eco/client.rs:395-400` ; `HelloAsync`, `EcoClient.cs:199-231`). Tant que ces deux fonctions ne sont pas
tolérantes, personne n'annonce autre chose que `protocol:1`. Ajouter `versions:[1]` au `hello` est sans danger
(champ inconnu ignoré). **v2 n'existe pas** : `versions` vaut `[1]` partout, le mécanisme est posé sans rien négocier.

## Étapes

1. **Contrat, schéma, ADR (S).** `protocol.md` (tableau du versionnage l. 56-67, manifeste l. 85-97, tube l. 185-205,
   `shared.json` l. 99-165, erreur `version` l. 421, décisions l. 431-452), `manifest.schema.json` (`pid`, `startedAt`
   optionnels), test de schéma `src/eco/manifeste.rs:47-140`. SN : nouvel ADR dans `docs\decisions\` (033 à 037 existent).
2. **`kind` inconnu ignoré (S, chaque dépôt seul).** SF : `trame.rs:106-110` (`Erreur::KindInconnu`),
   `serveur.rs:247-270` : aucune réponse, une ligne de journal INFO ou AVERT (jamais ERREUR : le Hub lit les lignes
   ERREUR pour la page Santé), au plus une ligne par connexion. SN : `EcoProtocol.cs:182-209`, `EcoServer.cs:411-435`.
   Effet N−1 : un ancien pair qui envoie un `kind` inconnu n'a plus `invalide`, il se dégrade en `Delai` après 300 ms.
3. **`versions` et repli (décision 1).**
   - 3a lecteurs tolérants (M par dépôt) : SF `trame.rs:75-153`, `analyser_reponse` l. 244, `controler_hello`
     (intersection avec les versions propres, pair sans `versions` = v1, intersection vide = `Issue::Protocole`, version
     retenue gardée dans le cache du `hello` de 60 s), `trame_sortante` l. 232 ; SN `EcoProtocol.cs:211-228, 333-359,
     381-443`, `EcoClient.cs:199-231, 311-318`, `EcoAppCatalog.cs:310`, `EcoHealth.cs:96`, `AppRow.cs:80`, `HubPageTexts.cs:260`.
   - 3b émetteurs (S), après 3a des deux côtés : SF `reponse_hello` (`trame.rs:191`) et l'erreur `version` ;
     SN `EcoServer.cs:522-535, 589-594`. Pas de `versions` dans le manifeste.
4. **Tube `Eco.<app>.<SID>` (L, la plus risquée : sécurité, client et Hub).**
   - 4a le serveur écoute les deux noms : SF `mod.rs:49-79, 173-184`, `serveur.rs:348-407` (une première instance
     `FILE_FLAG_FIRST_PIPE_INSTANCE` par nom ; si un nom est pris, l'autre reste utilisable, trace AVERT au plus) ;
     mode essai `SPACEFILES_PIPE` inchangé. SN : `EcoProtocol.cs:498-524`, `EcoServer.cs`, `EcoHost.cs`,
     `IslandWindow.Eco.cs:46`.
   - 4b le client essaie le nouveau nom puis l'ancien : SF `client.rs:76-92` + appelants `disque.rs:48`, `terminal.rs:38`,
     `progression.rs:196` (le SID vient d'un endroit commun) ; l'absence du tube n'est pas une faute (pas de répit de 5 s) ;
     le cache du `hello` mémorise le nom qui a répondu. SN : `SpaceFilesProtocol.cs:170`, `EcoClient.cs:111-190`,
     `EcoManifestParser.cs:168` (`IsPipeName` accepte-t-il un SID ?), `EcoAppCatalog.cs:294-356`.
   - Sécurité inchangée : DACL du SID, intégrité moyenne, `PIPE_REJECT_REMOTE_CLIENTS`, contrôle de l'exe du serveur.
5. **Manifeste `pid` + `startedAt`.**
   - 5a lecteurs (S) : SN `EcoManifestParser.cs`, `EcoManifest.cs:36-44`, `EcoAppCatalog.cs:286-394` (pid mort = arrêtée,
     sans sonder) ; SF `client.rs:163-225` : le `pid` est un indice seulement, `serveur_fiable` reste l'autorité.
   - 5b émetteurs (S) : SF `manifeste.rs:13-45` (écrit après le tube ; écriture atomique déjà en place), SN `EcoHost.cs:77-89`
     (écrit avant le tube : écart connu, ne pas changer).
   - 5c : désinstalleur SF déjà fait (QIN-04) ; SN à vérifier (MSIX retire-t-il `spacenotch.json` ?). Un `pid` n'est vivant que si
     le processus existe ET que son heure de création colle à `startedAt`. Pid mort = ignoré, pas supprimé sans action explicite.
6. **`shared.json` fusion par clé + atomique.** SF n'écrit pas `shared.json` en usage (code d'écriture en `#[cfg(test)]`,
   `partage.rs:364-390`) : seulement des tests de lecture qui fixent le contrat. Le Hub est le premier écrivain :
   `EcoSharedWriter.cs` relit juste avant, ne change que sa clé, garde les clés inconnues, écrit par fichier temporaire
   puis remplacement, n'écrase jamais un fichier abîmé sauf « Réinitialiser ». Limite à écrire dans le contrat : sans verrou,
   deux écrivains à quelques millisecondes d'écart peuvent encore perdre une écriture.
7. **Tests N / N−1** : faux pairs N−1 figés dans chaque dépôt. Cas listés par l'agent : `hello` sans `versions` (= v1),
   `versions:[1,2]`, `[2,3]` (intersection vide, répit 5 s), `versions` mal formé, cache du `hello` ; `kind` inconnu sans
   réponse et connexion encore utilisable ; ancien nom seul, nouveau nom seul, les deux, imposteur (`NonFiable`) ; manifeste sans `pid`,
   `pid` vivant, mort, réutilisé ; `shared.json` coupé, concurrent, verrouillé, absent. Tests existants à adapter, pas à supprimer :
   `hello_d_un_protocole_plus_recent` (`client.rs:648-666`), `nom_du_tube` (`mod.rs:219-229`),
   `un_second_serveur_ne_prend_pas_le_nom` (`serveur.rs:619`). Preuve croisée binaire N−1 / N dans `tools\bench\`.

## Risques notés

1. Le Hub lit le journal de SF (format `AAAA-MM-JJ HH:MM:SS NIVEAU module message`) : ne pas le changer ; lignes QA1 en INFO/AVERT.
2. Ne pas toucher à la valeur Run `SpaceFilesWinE` ni à la classe `SpaceFilesResident`.
3. Hub N−1 face à un manifeste N : si `IsPipeName` refuse un SID, la ligne devient « illisible » : tester avant de mettre le nouveau nom dans `pipe`.
4. Réutilisation du pid (voir 5c). 5. Ordre manifeste/tube SF (après) et SN (avant) : ne pas le changer sans demande.
6. Journal bavard : borner. 7. Les appels Bash vers le dépôt C# ont été réécrits par un hook pendant la rédaction du plan.

## Ordre de livraison

- Seul dans SF (lecteurs tolérants ou champs ignorés) : étapes 1, 2, 3a, 3b, 4a, 5b, 5c.
- Même jour ou jour suivant dans les deux dépôts : tous les lecteurs tolérants (2, 3a, 4a, 5a, 6), puis 4b (sûr seul grâce au repli
  mais utile seulement quand l'autre écoute le nouveau nom), puis 3b et 5b côté SN.
- Retrait de l'ancien nom : hors QA1.

## Tailles

Contrat S ; `kind` S ; 3a M à L ; 3b S ; 4a M à L ; 4b M à L ; 5a S ; 5b S ; 5c S/M ; 6 S à M ; preuve croisée M.

## Questions encore ouvertes pour l'auteur

1. Faut-il l'identifiant de session dans le nom (`Eco.<app>.<SID>.<session>`) ? L'espace de noms des tubes est global à la machine :
   sans cela, une seconde session du même utilisateur (bureau à distance, changement rapide) n'obtient pas de tube.
2. Le champ `pipe` du manifeste annonce-t-il le nouveau nom, l'ancien ou les deux ? (impact sur un Hub N−1)
3. Format de `startedAt` : ISO 8601 UTC (recommandé) ou millisecondes Unix.
4. Qui nettoie un manifeste dont le `pid` est mort (recommandation : le Hub le propose, une app ne supprime que le sien).
5. Le MSIX de SpaceNotch retire-t-il `spacenotch.json` ? (à vérifier dans `packaging\` et `Setup\`)
6. Niveau de journal du `kind` inconnu (INFO ou AVERT) ; même traitement pour un `event` ou une `reply` reçus par un serveur ?
7. Condition de fin de transition (retrait de l'ancien nom) à citer dans le contrat.
8. Instances par nom : 4 par nom (8 au total) ou 4 réparties ?
9. SF écrira-t-il un jour `shared.json` (fusion par clé aussi en Rust) ?
10. Numéro d'ADR côté C# (038 libre ?). 11. `versions` seulement dans `hello` et l'erreur `version`, pas dans le manifeste : à confirmer.
12. Un `hello` avec `versions` mais sans `protocol` : v1 par défaut ou rejet ?

## Réponses de l'auteur (28/11/2026)

Questions 1 à 4, 6, 8, 11 et 12 tranchées ; restent ouvertes : 5 (MSIX de SpaceNotch, à vérifier côté C#), 7 (fin de transition), 9 (SF écrivain de `shared.json`), 10 (numéro d'ADR).

1. Nom du tube : **SID seul**, pas d'identifiant de session (la seconde session du même utilisateur n'a pas de tube, déjà journalisé).
2. Champ `pipe` du manifeste : **ancien nom** pendant la transition ; bascule à la fin de la transition.
3. `startedAt` : **ISO 8601 UTC**.
4. Pid mort : **le Hub propose le nettoyage, chaque application ne retire que son propre manifeste**.
6. `kind` inconnu : **AVERT, une ligne par connexion** ; `event` et `reply` restent traités comme aujourd'hui.
8. Instances : **4 par nom** (8 au total).
11. `versions` : **seulement dans `hello` et l'erreur `version`**, pas dans le manifeste.
12. `hello` avec `versions` sans `protocol` : **lire `versions`, sinon v1**.
