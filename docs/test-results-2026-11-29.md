# Résultats des tests du 28-29/11/2026 au soir (RTX 5060 8 Go, Ryzen 5 9600X)

Toutes les parties : release v2026.11.28.03 + nos modifications, `--series-s --dlss quality --framegen 2`, même sauvegarde,
trajet joué par l'utilisateur. Les logs sont dans `%LOCALAPPDATA%\victory\logs`.

| Partie | Log | Exe | Ajouté |
|---|---|---|---|
| A | 20261128-225718-23116 | release .03 seule | rien (pool de textures allumé) |
| B | 20261128-230735-8100 | `perf/integration-3` | .03 + #614 + #501 + pool coupé sur 8 Go + helper priority + `SUBMIT_PRIORITY=2` + `REFRESH_AT_SUBMIT=1` |
| C | 20261128-232925-28724 | `perf/texture-room` (83e18df) | B + `TEXTURE_ROOM_FG_PERCENT=88` + `CARD_ROOM_FOR_TARGETS_MB=1536` |
| D | 20261128-235457-30336 | `perf/integration-4` | B + `REFRESH_AT_SUBMIT=2` + `REFRESH_THREADS=4` + `PIPELINE_ASKED=1` + `TEXTURE_ROOM_MARGIN_MB=1280` + `CARD_ROOM_FOR_TARGETS_MB=1536` |

## Le tableau

| | A (.03 seule) | B | C | D (tout) |
|---|---|---|---|---|
| Durée | 3:56 | 8:19 | 12:22 | 9:00 |
| Fin | fermé | fermé | **crash GPU** (device removed) | fermé par nous |
| Manques de VRAM | **1 898** | 0 | 93 | 0 |
| Échecs DLSS | 135 / 207 | 0 | 19 | 0 |
| Copies périmées | — | 0 | 2 | 0 |
| fps p10 / médiane / p90 | 1,6 / 14,4 / 19,0 | 1,8 / 14,5 / 22,8 | 2,1 / 7,1 / 20,9 | 1,5 / 11,4 / 20,5 |
| GPU ms/image | 11,2 | 13,4 | 71,2 | 45,8 |
| Thread d'envoi ms/image | 77 | 100 | 136 | 114 |
| Draws non dessinés / image | 427 | 908 | 1 280 | 1 106 |
| Carte : moyenne / max Mo | 5 724 / 7 066 | 5 096 / 5 883 | 5 290 / 6 945 | 5 152 / 5 961 |
| Ligne de la file des textures Mo | 5 314 | 5 172 | 5 562 | **5 048** |
| File « pleine » | 36 / 43 | 79 / 88 | 111 / 129 | 84 / 95 |
| Textures dues, moyenne | 3 597 | 6 895 | 5 644 | 8 000 |

Les scènes ne sont pas identiques d'une partie à l'autre : les fps se comparent avec prudence. Plantage, VRAM et textures dues se
comparent bien.

## Ce qui est acquis

- **Le pool de textures coupé sur 8 Go** fait toute la différence de stabilité : A manque de VRAM au bout d'1 min, B et D jamais.
- **Aucune copie périmée** dans D, avec les mises à jour en avance sur 4 threads (`REFRESH_AT_SUBMIT=2`). Les 2 de C viendraient
  des remappages de pages, pas de l'avance (à confirmer avec la trace ajoutée, 32bba05).

## Ce qui ne marche pas encore

1. **Textures qui n'arrivent pas.** La file est pleine dans 84 relevés sur 95, et 8 000 textures attendent en moyenne.
   - Dans D, la marge de 1 280 Mo a **baissé** la ligne (5 048 Mo, contre 5 172 à 80 % dans B), parce que le budget n'était que de
     6,3 Go. C'est une erreur de réglage de ma part, et elle a empiré les choses.
   - Le fond du problème : sur 5,75 Go utilisés, les textures vivantes ne font que 3,0 Go (1,6 Go remplies par le titre, 1,35 Go de
     render targets). Les **2,75 Go restants** (copies de la mémoire du titre sur la carte, DLSS, frame gen…) ne sont pas détaillés.
     C'est là qu'il faut trouver de la place.
   - Le budget que Windows donne au jeu n'est que de 6,3 Go sur 7,9 : les autres programmes ouverts (navigateur, Claude…) prennent le reste.
   - Le passage sur les textures « picked by index » coûte 1,7 s par 5 s, dont 0,96 s à se demander si une copie est à jour.
2. **Objets non dessinés : ce n'est pas la compilation.** Sur 25 relevés à plus de 1 500 draws non dessinés, 19 n'ont **aucun**
   pipeline en cours de compilation (`0 being made`). `VICTORY_PIPELINE_ASKED` ne peut donc rien y faire. Ces draws sont abandonnés
   pour une autre raison (bind raté, index buffer introuvable, shader non traduit…), et c'est sans doute une bonne partie des
   « textures pas affichées ». De 00:02 à 00:04, dans la nouvelle zone, 2 500 draws par image manquent pendant deux minutes.
3. **Freezes.**
   - L'attente de mémoire neuve (« new memory waited for ») cumule **78 s sur 9 min**, avec un pic à 1,19 s.
   - Le GPU a des pics de 470 à 835 ms (00:02:08, 00:02:50).
   - À 23:56:40, les mises à jour sur le thread d'envoi prennent 942 ms, alors que l'avance n'en a fait que 33. Ce qu'elle laisse à la
     soumission, ce sont surtout les copies « écrites par des shaders » (2 000 à 3 000 par image) et les vues gardées (~1 000).

## Ce qui est demandé aux agents

| Agent | Travail |
|---|---|
| Textures (`perf/texture-room`) | Détailler les 2,75 Go qui ne sont pas des textures, et en libérer. Une ligne jamais plus basse qu'avant : max(80 %, budget − marge). Faire passer en premier les textures proches de la caméra. Alléger le passage « picked by index ». |
| Pipelines (`perf/pipeline-threads`) | Compter par cause les draws abandonnés quand rien ne compile, dans le log du build release, puis corriger la cause principale. |
| Mises à jour (`perf/refresh-parallel`) | L'attente de mémoire neuve (78 s), les pics GPU, et les copies « écrites par des shaders » que l'avance laisse au thread d'envoi. |

Rien n'a été poussé, ouvert ni commenté.

## Partie E (29/11, 10:39) : toutes les branches réunies, réglées

Log `20261129-103901-3256`, exe `perf/integration-4` (f73a1c9), 15 min 48, fermée par l'utilisateur. Réglages : ceux de D, avec en plus
`VICTORY_REFRESH_WHOLE=1 VICTORY_BURY_ASIDE=1 VICTORY_WAIT_RESIDENT_UPLOADS=0`, et `VICTORY_TEXTURE_ROOM_MARGIN_MB=1024` au lieu de 1280.

| | B (int-3) | D | **E** |
|---|---|---|---|
| Fin | fermé | fermé par nous | **fermé, 15:48** |
| Manques de VRAM / échecs DLSS | 0 / 0 | 0 / 0 | **0 / 0** |
| Copies périmées | 0 | 0 | **1** |
| fps p10 / médiane / p90 | 1,8 / 14,5 / 22,8 | 1,5 / 11,4 / 20,5 | **5,9 / 18,8 / 22,8** |
| ms/image | 221 | 251 | **84** |
| GPU ms/image | 13,4 | 45,8 | **2,1** |
| Thread d'envoi ms/image | 100 | 114 | **54** |
| dont remises à jour | 38,7 | 44,5 | **27,5** |
| Textures dues, moyenne | 6 895 | 8 000 | **4 582** |
| File « pleine » | 79 / 88 | 84 / 95 | 159 / 177 |
| Génération d'images : images montrées/s | 21,7 | 21,2 | **32,5** |

### Le goulot : le thread d'envoi, et presque rien d'autre

- Une image dure en moyenne 53 ms (18,8 fps), et le thread d'envoi y passe **54 ms**. La carte, elle, ne travaille que 2 ms. Le jeu est
  donc limité par ce seul thread.
- Ses 54 ms par image (moyenne, p90 entre parenthèses) :

  | Poste | ms |
  |---|---|
  | étapes des listes | 35,6 (66,6) |
  | dont remises à jour | 27,5 (53,4) |
  | dont copies et remplissages | 5,7 |
  | copies en mémoire carte | 5,6 |
  | write watch | 3,1 |
  | reste | ~4 |

- **Les remises à jour** : 9 700 par image en 50 passes, dont **8 650 (89 %) ne copient rien**. 9 100 sont faites sur plusieurs threads,
  mais le thread d'envoi attend qu'elles finissent. C'est la vérification de « rien n'a changé » qui coûte, pas la copie.
- Les traducteurs de listes attendent par moments de la mémoire neuve (jusqu'à 513 fois et 79 ms dans une image). Ce sont les pics,
  pas la moyenne.

### Les objets non dessinés : surtout le ray tracing coupé

Le nouveau compteur par cause dit que presque tous les draws abandonnés sont des **passes de ray tracing** (« ray-tracing builder off »),
jusqu'à 4 450 par image dans les nouvelles zones. Ils sont laissés de côté exprès, parce que la release n'active pas le ray tracing. Le
reste est faible : 146 au plus « binding failed », quelques « shader that does not translate » (wave64 sans traduction wave32) et
presque aucun « being made ». Ce qui manque à l'écran pourrait donc être des **ombres, reflets ou éclairages en ray tracing**, plutôt que
des objets. À vérifier en jeu.

### Textures

- Plus de va-et-vient : 59 360 textures relâchées, dont 553 seulement redemandées dans les 10 s.
- La file reste pleine (159 relevés sur 177). La ligne est à 5,55 Go pour 5,76 Go utilisés.
- Répartition de la carte : **3,0 Go de textures et de render targets**, **0,99 Go de copies carte des buffers du titre**, et
  **1,75 Go de reste** (DLSS, génération d'images, heaps, pilote), sur un budget de 6,57 Go.
- Le passage sur les textures prises par index n'est plus affiché comme avant, et la part « asking whether a host copy holds » n'y
  apparaît plus.

### Copie périmée

Une seule, à 10:48:19 : une copie de 4 Mo à `0x98bc00000`, la même zone que dans la partie C. Cette fois la trace dit
`this_one_ahead=true thread="victory-refresh-ahead-3"` : c'est l'avance qui l'a remise à jour, probablement à cause de
`VICTORY_REFRESH_WHOLE=1`.

### RAM du PC

- Le PC a **16 Go** (15,1 utilisables). Il a deux fichiers d'échange : 13,7 Go sur C: et 24,6 Go sur D:, soit une limite de mémoire
  engagée de 52,5 Go.
- **Les pics d'utilisation des fichiers d'échange depuis le démarrage sont de 7,6 Go (C:) et 16,4 Go (D:).** Quelque chose, très
  probablement le jeu, a donc engagé bien plus que les 16 Go de RAM. Windows a dû écrire une partie de la mémoire sur le disque, ce qui
  peut aussi causer des freezes.
- Windows n'a enregistré aucun manque de mémoire (aucun événement 2004).
- Le journal du jeu ne donne pas la mémoire du processus. `scripts/mem-watch.ps1` la relève toutes les 5 s pendant la prochaine partie
  (mémoire engagée, mémoire en RAM, RAM libre).
- La mémoire du titre Series S (environ 10 Go), les copies hôte de cette mémoire, et les copies des niveaux de textures (« 22 GB of
  title memory whole » vues depuis le début) sont les suspects. La prochaine partie dira combien.

## Partie F (29/11, 12:08) : E + `VICTORY_REFRESH_GUARDED=1`, avec la mesure de la RAM

Log `20261129-110820-7244`, exe `perf/integration-4` (avec 3720382 et b7e3e3a8), 12 min 28, fermée par l'utilisateur. Relevé
`victory-mem-20261129-120700.csv` (`scripts/mem-watch.ps1`). Les deux parties ne montrent pas la même scène.

| | E | **F** |
|---|---|---|
| Fin | fermé | **fermé, 12:28** |
| Manques de VRAM / échecs DLSS / copies périmées | 0 / 0 / 1 | **0 / 0 / 0** |
| fps p10 / médiane / p90 | 5,9 / 18,8 / 22,8 | 3,8 / 15,9 / 20,2 |
| Relevés monde sous 5 fps | 6 % | 12 % |
| Thread d'envoi ms/image | 54,1 | **43,0** |
| dont remises à jour | 27,5 | **19,8** |
| Draws non dessinés / image | 803 | **164** |
| File « pleine » | 159 / 177 | **77 / 139** |
| Textures dues, moyenne | 4 582 | 5 594 |

- `GUARDED=1` fait ce qu'on attendait. Le thread d'envoi passe de 54 à 43 ms, et la ligne de l'avance dit **0 « guarded views »**
  laissée à la soumission (il en restait 1 337).
- Ce qui reste à la soumission : 1 605 copies « written by shaders » et 324 fenêtres hors buffers par image.
- Les vérifications qui ne copient rien coûtent 4,8 ms en tout sur tous les threads pour 8 191 copies. Les 213 vraies copies prennent
  14,8 ms. L'agent avait raison : **ce sont les copies qui coûtent, pas les vérifications.**
- Pourtant, la médiane baisse et il y a deux fois plus de moments sous 5 fps. La raison est la RAM.

### La RAM : le vrai goulot de cette partie

| Heure (locale) | Privé engagé | En RAM (working set) | Défauts de page / s |
|---|---|---|---|
| 12:08 (menu) | 6,9 Go | 3,9 Go | ~400 |
| 12:10:09 | 9,6 Go | 7,5 Go | 16 000 |
| 12:10:16 | **15,2 Go** | 7,2 Go | **270 000** |
| 12:10:49 | 18,0 Go | 5,8 Go | 70 000 |
| 12:12 à 12:20 | 17 à 18,3 Go | 5 à 6 Go | 10 000 à 130 000 |

- En entrant dans le monde, **la mémoire privée du jeu prend +5,6 Go en 7 secondes**, puis monte jusqu'à **18,3 Go**, sur un PC de
  16 Go. Il faut ajouter **4,6 Go de sections partagées** : les pages physiques du titre, comptées à part.
- Windows ne garde que 5 à 6 Go du jeu en RAM. Le reste part dans le fichier d'échange, d'où **jusqu'à 270 000 défauts de page par
  seconde**. **La RAM libre du PC tombe à 79 Mo.** Chaque accès à une page sortie vers le disque bloque un thread : ce sont des freezes.
- Ce que l'hôte sait compter ne fait que **~0,5 Go** : shaders 188 Mo, traductions 100 Mo, upload 150 Mo, staging 70 Mo, bibliothèque de
  pipelines 30 Mo. **Il reste environ 17 Go privés non expliqués.**
- Ce que le titre a demandé (xmem, total depuis le début) :
  - **16,6 Go en 256 blocs de 64 Mo** (protection 0x4, kind 0x42000) ;
  - 16 Go en un seul bloc (protection 0x801) ;
  - 4 Go, 1,8 Go, 1,4 Go et 1,3 Go en blocs plus gros.

  Si les 256 blocs de 64 Mo sont engagés d'un coup, ou recopiés par nos copies hôte, ils expliquent le privé.
- Le PC engageait déjà environ 22 Go avant le jeu (33 Go au total, dont 11 pour le jeu au menu) : les autres programmes ouverts, dont les
  sessions de Claude et les compilations.

### Le temps d'une image

En médiane, une image fait 63 ms : 40 ms de préparation, dont 25 de copies, puis **9 ms de « copying back »** (1,2 Mo relus de la
carte vers la mémoire du titre), 2 ms de GPU, et le reste. Les threads du titre attendent 23 ms à chaque present : c'est le titre
qui nous attend. Après le thread d'envoi, la relecture de 9 ms par image est le prochain poste.

## Partie G (29/11, 12:32) : les réglages de F, PC dégagé, avec les lignes mémoire détaillées

Log `20261129-113247-26028`, exe `perf/integration-4` (avec 96d2644 et 6dfa11d7), 7 min 31. Je l'ai fermée pour passer à la
release v2026.11.29.01, ce qui explique `end = cut off`. Les 231 lignes `ERROR` sont toutes le message de Streamline
`getRefreshRate: Window handle … is not a valid window` à la fermeture, sans gravité.

| | F | **G** |
|---|---|---|
| Manques de VRAM / échecs DLSS / copies périmées | 0 / 0 / 0 | **0 / 0 / 0** |
| fps p10 / médiane / p90 | 3,8 / 15,9 / 20,2 | **10,8 / 18,3 / 20,9** |
| ms/image moyen | 109 | **70** |
| Thread d'envoi ms/image | 43,0 | **33,1** |
| dont remises à jour | 19,8 | **15,1** |
| File « pleine » | 77 / 139 | **18 / 85** |

Même exe et mêmes réglages que F, mais avec moins de programmes ouverts à côté : le p10 passe de 3,8 à 10,8 fps. La RAM disponible
compte donc beaucoup.

### Où vont les ~17 Go privés (lignes « the process's memory » et « host copies of title memory now »)

| Poste | Go |
|---|---|
| Mémoire de la carte utilisée (comptée aussi dans le privé sous WDDM) | 5,3 |
| Mémoire du PC utilisée par la carte (ressources NON_LOCAL) | 4,2 à 4,5 |
| dont copies hôte de la mémoire du titre en RAM (4 290 copies) | **3,3** |
| Copies de ces buffers sur la carte | 0,98 |
| Engagé par le titre (XMemVirtualAlloc) | 2,9 |
| Shaders, traductions, upload, staging, bibliothèque | ~0,5 |

- **Le pic à l'entrée dans le monde se reproduit** : le privé passe de 7,6 à 15,6 Go en 40 s. La mémoire de la carte passe de 1,5 à
  5,1 Go, et la mémoire du PC utilisée par la carte de 0,7 à 3,5 Go, avec 269 000 défauts de page par seconde.
- **0 Mo de snapshots de comparaison** : ce n'est pas là qu'il faut chercher. Le levier est le côté CPU des copies carte et les copies
  hôte qui ne font que répéter la mémoire du titre (estimation de l'agent multithreading : 0,5 à 0,7 Go récupérables).
- `main` (v2026.11.29.01) a déjà, pour les PC de 16 Go, `VICTORY_WINDOW_KB=1024 VICTORY_WINDOW_TAILS=1` dans
  `scripts/play-foxhound.ps1`. D'après son commentaire, les fenêtres des copies hôte passent de 3 400 à 2 598 Mo. À mesurer ici.

## Partie H (29/11, 12:58) : v2026.11.29.01 + cette PR

Exe de la branche `pr/rtx5060-8gb-perf`, 12 min 17, fermée proprement. Les réglages sont ceux de G, avec
`VICTORY_TEXTURE_ROOM_MARGIN_MB=768` et sans `PIPELINE_ASKED` ni `CARD_ROOM_FOR_TARGETS_MB`. Le journal brut et le relevé mémoire
restent hors du dépôt. Les [outils de benchmark](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/2571) sont disponibles dans une PR dédiée.

| | G (.03 + nos branches) | **H (v2026.11.29.01 + cette PR)** |
|---|---|---|
| Fin | coupée par nous | **fermée proprement** |
| Manques de VRAM / échecs DLSS / copies périmées | 0 / 0 / 0 | **0 / 0 / 0** |
| Lignes `ERROR` | 231 (Streamline à la fermeture) | 6 |
| Thread d'envoi ms/image | 33,1 | **88,5** |
| dont remises à jour | 15,1 | **44,8** |
| Textures dues, moyenne | 5 109 | **11 506** |
| Privé max (`mem-watch.ps1`) | ~17,5 Go | **21,5 Go** |
| RAM libre min | — | 152 Mo |

- **Ce n'est pas un gain sur cette base, c'est même un recul.** Le thread d'envoi et les remises à jour coûtent deux à trois fois plus
  que sur la .03. Il faut le comparer à la release v2026.11.29.01 seule, avec les mêmes options, avant de conclure ce qui en est la
  cause : nos réglages sur ce nouveau chemin (#614 absent), ou la release elle-même.
- Au moment de cette première analyse de H, le parseur ne lisait pas encore les lignes fps et room de v2026.11.29.01.
  Le tableau de la partie I reprend H avec le parseur adapté.
- Le privé monte jusqu'à 21,5 Go malgré `VICTORY_WINDOW_KB=1024`, et la RAM libre tombe à 152 Mo. Le paging reste la limite sur un PC
  de 16 Go.

## Protocole des parties suivantes (I et après)

Repris de G et H. **Une seule chose change d'une partie à l'autre** : l'exe ou un réglage, celui que donne le manager.

1. **Avant** : le oui de l'utilisateur dans le chat. Aucune compilation en cours (`Get-Process cargo, rustc, link -ErrorAction
   SilentlyContinue` ne renvoie rien). Fermer navigateurs, Discord, launchers, éditeurs, tout ce qui garde de la RAM (G contre F :
   p10 de 3,8 à 10,8 fps rien qu'en dégageant le PC). Pas de `victory.exe` déjà ouvert.
2. **Relevé mémoire**, dans un PowerShell à part, lancé avant le jeu (il attend `victory.exe` et s'arrête 30 s après la fin) :

   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts\mem-watch.ps1
   ```

3. **Commande** (celle de H, relevée dans l'en-tête de son log ; `<exe>` est celui que donne le manager, le F1 menu n'y ajoute
   que `VICTORY_MENU_FRAMEGEN=2`, déjà demandé) :

   ```powershell
   & $victory play $jeu --series-s --res 1440 --dlss quality --framegen 2 --fg-type auto --fps 1000 --set VICTORY_LAZY_COMPARE_MB=64 --set VICTORY_LAZY_NARROW=1 --set VICTORY_SUBMIT_PRIORITY=2 --set VICTORY_REFRESH_AT_SUBMIT=2 --set VICTORY_REFRESH_THREADS=4 --set VICTORY_REFRESH_WHOLE=1 --set VICTORY_REFRESH_GUARDED=1 --set VICTORY_REFRESH_CHECK=1 --set VICTORY_BURY_ASIDE=1 --set VICTORY_WAIT_RESIDENT_UPLOADS=0 --set VICTORY_TEXTURE_ROOM_MARGIN_MB=768
   ```

   Renseigner `$victory` et `$jeu` avec les chemins des deux exécutables. Le seul réglage changé s'ajoute en un `--set` de plus (ou en retire un). Pour la release seule, mêmes options.
   Le premier lancement d'un exe peut redémarrer une fois (préchauffage) : c'est normal.
4. **Parcours** : la même sauvegarde, le même trajet que G et H, à pied puis en voiture dans la ville, sans menus ni pause.
   **Durée : 10 min dans le monde**, comptées depuis l'arrivée dans le monde (G : 7:31, H : 12:17). Noter l'heure des freezes,
   des textures floues ou manquantes et des objets absents.
5. **Fin** : fermer la fenêtre du jeu (croix ou Alt+F4), pas le Gestionnaire des tâches, pour que le log se termine par `end =
   closed` et garde ses lignes de fin. Attendre que `mem-watch.ps1` affiche son résumé (privé max, RAM libre min).
6. **Fichiers** : prendre le dernier `victory-nvidia-play-*.log` et le dernier `victory-mem-*.csv` dans `%LOCALAPPDATA%\victory\logs`,
   et `crashes.log` dans le répertoire de données local de VIctory si la partie a planté. Conserver les captures hors du dépôt et comparer avec G et H :

   ```powershell
   python -I scripts\bench.py <log G> <log H> <log de la partie>
   ```

   Rapport : fps médiane / p10, thread d'envoi (dont remises à jour), manques de VRAM, privé max et RAM libre min, textures dues,
   freezes observés.

## Partie I (29/11, 14:00) : v2026.11.29.01 seule, la base de H

Exe `D:\VIctory-release-2026.11.29.01\victory.exe`, même ligne de commande que H (`--series-s --res 1440 --dlss quality
--framegen 2 --fg-type auto --fps 1000` et les mêmes `--set`), même parcours, lancée par `scripts/bench-run.ps1` et fermée
proprement après 12 min 30 (dont environ 5 min de chargement sans ligne de log, comme pour H). `victory preload --used` a été lancé
avant la partie : les 3 032 pipelines étaient déjà là, car la release et la PR ont le même traducteur. Le log tient sur 7 min 31,
contre 12 min 17 pour H. Pour comparer des parcours de même longueur, la colonne « H, 7 min 31 » garde les 7 min 31 du début du
log de H. Les chiffres viennent de `scripts/bench.py` (qui lit maintenant le format v2026.11.29.01), le privé de `mem-watch.ps1`.

| | H entière (.01 + PR) | H, 7 min 31 | **I (.01 seule)** |
|---|---|---|---|
| Fin | fermée | — | **fermée** |
| fps p10 / médiane / p90 | 3,6 / 12,7 / 15,7 | 3,6 / 12,3 / 15,9 | **3,6 / 10,3 / 13,2** |
| ms/image moyenne | 126 | 145 | **151** |
| copies ms (monde) | 50,1 | 57,2 | **91,6** |
| Thread d'envoi ms/image | 88,5 | 94,5 | **120,1** |
| dont remises à jour | 44,8 | 50,3 | **72,8** |
| Manques de VRAM | 0 | 0 | **1 (à 3:38)** |
| Pipelines refusés (mesh, 0x8007000e) | 0 | — | **8** |
| Mémoire de la carte moy. / max Mo | 5 346 / 6 383 | 4 906 / 5 871 | **6 262 / 6 869** |
| File des textures pleine | 125 / 135 | 71 / 81 | **74 / 81** |
| Textures dues moy. / max | 11 506 / 22 260 | 11 114 / 22 260 | **3 677 / 18 301** |
| Images de frame gen montrées /s | 19,3 | 16,5 | **14,3** |
| Privé max (`mem-watch.ps1`) | 21,5 Go | — | **21,7 Go** |
| RAM libre min | 152 Mo | — | **63 Mo** |

Ce que la release règle autrement que la PR (lu dans les switches de l'en-tête) : `VICTORY_TEXTURE_POOL=1` (0 avec la PR),
`VICTORY_HELPER_PRIORITY=1` (`on`), et ni `VICTORY_WINDOW_KB` ni `VICTORY_WINDOW_TAILS`.

- **Le recul de H vient de la release v2026.11.29.01, pas de la PR.** Seule et sur le même parcours, la release fait pire que H :
  le thread d'envoi passe à 120 ms (94,5 pour H sur la même durée), dont 73 ms de remises à jour (50), et la médiane à 10,3 fps
  (12,3). La PR enlève donc environ un quart du temps du thread d'envoi, sans revenir aux 33 ms de G (.03).
- **La seule chose que la release fait mieux, c'est la file des textures** (3 677 dues en moyenne, contre 11 114). C'est
  vraisemblablement l'effet de son `VICTORY_TEXTURE_POOL=1` : elle garde plus de mémoire de carte (6,3 Go en moyenne, 268 Mo libres
  dans les blocs de textures), au prix d'un manque de VRAM et de 8 pipelines mesh refusés par manque de mémoire.
- **Le privé engagé est le même** (21,7 Go contre 21,5), et la RAM libre tombe à 63 Mo : le paging sur 16 Go vient de la release,
  pas de la PR.
- Limites : une seule partie de chaque côté, et pas exactement le même chemin dans le jeu ; les écarts (+27 % sur le thread
  d'envoi, +45 % sur les remises à jour) vont tous dans le même sens que les fps. Pour
  retrouver G, il faut chercher ce qui a changé entre la .03 et la .01 dans les remises à jour (`refreshes`).

Le log et le relevé de mémoire de I restent hors du dépôt, dans `%LOCALAPPDATA%\victory\logs` :
`victory-nvidia-play-20261129-130029-19252.log` et `victory-mem-20261129-140029.csv`. Les captures de H restent également hors du dépôt.

## Partie J (29/11, 14:23) : H + `VICTORY_WINDOW_KB=4096 VICTORY_WINDOW_TAILS=0`

Exe `D:\VIctory-NVIDIA-int5\target\release\victory.exe` (`perf/integration-5`), la commande du protocole avec les `--set` de H
(dont `VICTORY_REFRESH_CHECK=1`) et `--set VICTORY_WINDOW_KB=4096 --set VICTORY_WINDOW_TAILS=0`, lancée directement (sans
script) : la ligne switches du log montre bien 4096 et 0. Firefox et Discord fermés, 8,8 Go de RAM libre au départ. Jouée par
l'utilisateur, fenêtre fermée proprement à 14:41 (`end = closed`), log de 13 min 24. Les colonnes « 12 min 17 » et « 7 min 31 »
gardent le début des logs, pour comparer à H et à I sur la même durée. Chiffres de `scripts/bench.py`. Les copies Mo/image sont la
moyenne monde du champ `copies … MB` de la ligne fps, et les « refreshed » viennent de la ligne « the submission's refreshes per
frame ».

| | H (12:17) | **J, 12 min 17** | H, 7 min 31 | I (7:31) | **J, 7 min 31** |
|---|---|---|---|---|---|
| fps p10 / médiane / p90 | 3,6 / 12,7 / 15,7 | **8,3 / 12,4 / 15,8** | 3,6 / 12,3 / 15,9 | 3,6 / 10,3 / 13,2 | **4,8 / 13,0 / 16,5** |
| ms/image moyenne | 126 | **92** | 145 | 151 | **98** |
| Thread d'envoi ms/image | 88,5 | **68,6** | 94,5 | 120,1 | **57,9** |
| dont remises à jour | 44,8 | **39,0** | 50,3 | 72,8 | **33,0** |
| Copies Mo/image (monde) | 69,7 | **49,6** | 78,0 | 57,6 | **53,1** |
| Copies regardées / remises à jour par image | 9 358 / 1 194 | **7 532 / 1 189** | 8 817 / 1 155 | — | **7 006 / 1 145** |
| **Copies périmées** (`REFRESH_CHECK`) | 0 | **12** | 0 | 0 | **2** |
| Manques de VRAM | 0 | **1 (DLSS, 10:16)** | 0 | 1 | **0** |
| Mémoire de la carte moy. / max Mo | 5 346 / 6 383 | **5 473 / 6 913** | 4 906 / 5 871 | 6 262 / 6 869 | **4 685 / 6 416** |
| File des textures pleine | 125 / 135 | **112 / 139** | 71 / 81 | 74 / 81 | **58 / 85** |
| Textures dues moy. / max | 11 506 / 22 260 | **10 384 / 25 412** | 11 114 / 22 260 | 3 677 / 18 301 | **8 453 / 25 412** |
| Images de frame gen montrées /s | 19,3 | **20,5** | 16,5 | 14,3 | **18,0** |
| Privé max (`mem-watch.ps1`) | 21,5 Go | **21,2 Go** (log entier) | — | 21,7 Go | — |
| RAM libre min | 152 Mo | **119 Mo** (à 14:31) | — | 63 Mo | — |

- **Le thread d'envoi baisse nettement** : 68,6 ms contre 88,5 pour H (−22 %), 57,9 contre 94,5 sur 7 min 31. Les copies tombent de
  70 à 50 Mo par image, ce qui est proche des 40 Mo attendus. Les remises à jour ne baissent que de 13 % (39 ms au lieu des ~20
  attendues) : il y en a autant par image (~1 190), et c'est le nombre de copies regardées qui baisse (−20 %).
- **Le p10 remonte** (8,3 contre 3,6 fps), la médiane ne bouge pas (12,4 contre 12,7). Quatre relevés monde sont sous 5 fps : 3,4 à
  4,8 fps de 14:32:28 à 14:32:39, et 3,8 fps à 14:35:01.
- **Mais 12 copies périmées, contre 0 pour H et pour I.** 11 des 12 sont des copies à fenêtre (`window=true`, des copies de 6 Mo) :
  1 à 14:35:15 (copie 3624) et 10 à 14:36:40, toutes sur la copie 1876. Une autre, à 14:30:46, est une copie sur la carte. Avec des fenêtres de
  4 Mo sans queues, une partie de la mémoire du titre change sans être recopiée : c'est un risque d'image fausse (géométrie ou
  texture d'une image précédente). Sur 7 min 31, il n'y en a que 2.
- **RAM** : privé engagé max 21,2 Go (21,5 pour H), RAM libre min 119 Mo. Les fenêtres plus grandes ne coûtent donc pas de RAM sur
  cette partie, mais le paging reste la limite.
- **VRAM** : un avertissement « out of VRAM » de Streamline pendant un upscaling DLSS (14:38:19), puis la frame gen repasse à 2x à
  14:40:48 avec ce même avertissement. Pas de crash, pas de pipeline refusé.
- Limites : une seule partie, sans relevé des freezes ni des textures fait par l'utilisateur. Les fps se comparent avec prudence,
  le thread d'envoi et les copies mieux.

Le log et le relevé de mémoire restent hors du dépôt, dans `%LOCALAPPDATA%\victory\logs` :
`victory-nvidia-play-20261129-132325-5748.log` et `victory-mem-20261129-142324.csv`. Le résumé de `mem-watch.ps1` est vide sous
Windows PowerShell 5.1 (`Measure-Object -Property { … }` n'y accepte pas de bloc) : privé max et RAM libre min ont été lus dans le
CSV.

## Partie K (29/11, 16:47) : la PR + `fix/texture-queue`, `fix/transitions` et `fix/reflections`

Exe `D:\VIctory-NVIDIA-pr\target\release\victory.exe` construit sur `c670cd1f` (la PR et les trois branches fusionnées ; 939 tests
de `victory-gpu` passent). On la compare à la partie de 16:20 : même exe sans les trois branches, mêmes `--set`
(`REFRESH_CHECK=1`, `TEXTURE_ROOM_MARGIN_MB=768`, `TEXSPK_PASS_MS=8`, `WINDOW_KB=1024`, `WINDOW_TAILS=1`). Par rapport à elle,
la partie K retire `VICTORY_RAYMISS_KEEP=1` et ajoute `VICTORY_SAMPLED_MARKS=1 VICTORY_HELD_HOT=1 VICTORY_RAYMISS_SKY=0.25`.
**Plusieurs réglages changent à la fois**, à la demande de l'utilisateur. Firefox est fermé et il reste 6,6 Go de RAM libre au
départ (7,3 Go à 16:20). Le jeu est fermé proprement (`end = closed`) après 5 min 58, dont 4 min 45 dans le monde : la partie
dure moins que les 10 min du protocole.
Pour les deux parties, les lignes fps et room ont été relevées par un script à part, parce que `bench.py` ne lit pas encore le
format de cette base : on compte les lignes monde à partir de 1000 draws par image. Les autres lignes viennent de `bench.py`.

| | 16:20 (sans les branches) | **K** |
|---|---|---|
| Lignes monde (5 s) | 54 | 54 |
| fps p10 / médiane / p90 | 7,5 / 14,9 / 16,9 | **3,9 / 15,4 / 18,3** |
| ms/image moyenne | 93 | **136** |
| Copies ms / Mo par image (monde) | 47,5 / 63,6 | **76,2 / 67,1** |
| Thread d'envoi ms/image (dont remises à jour) | 73,9 (38,6) | **76,1 (42,0)** |
| Images dont les remises à jour dépassent 300 ms | 1 | **5** |
| Relevés monde sous 5 fps | 4 (le plus bas 2,2) | **6 (0,8 à 16:50:54, 0,9 à 16:52:02)** |
| Copies périmées (`REFRESH_CHECK`) | 0 | **0** |
| Manques de VRAM | 0 | **0** |
| Mémoire de carte moy. / max Mo (ligne de la file) | 6 035 / 6 811 (6 022) | **6 130 / 7 168 (6 099)** |
| File des textures sans place | 55 / 62 | **56 / 65** |
| Textures dues moy. / max | 19 124 / 31 729 | **22 280 / 31 330** |
| « texture picked by index changed after its upload » | 185 | **44** |
| Images de frame gen montrées /s | 17,3 | **21,9** |
| Privé max / RAM libre min (`mem-watch.ps1`) | 20,9 Go / 70 Mo | **21,3 Go / 39 Mo** |

- **Les deux freezes de K viennent des remises à jour du thread d'envoi, pas des trois branches.** À 16:50:54, une image dure
  1,2 s : 1 169 ms de remises à jour copient 239 Mo. À 16:52:02, 380 ms de remises à jour copient 108 Mo. Ces deux images arrivent
  quand la RAM libre tombe à 39 Mo : c'est le paging. Aucune des trois branches ne touche à ces copies (`fix/transitions` ne change
  que le compte de `REFRESH_CHECK`). Ces deux images suffisent à faire tomber le p10 (3,9 contre 7,5) et à faire monter la moyenne
  (136 ms contre 93).
- **Hors freezes, K est un peu meilleure** : médiane 15,4 contre 14,9, p90 18,3 contre 16,9, et 21,9 images de frame gen par
  seconde contre 17,3. Sur une seule partie de 5 min, l'écart reste dans le bruit.
- **Textures** : les avertissements « texture changed after its upload with nothing to tell » passent de 185 à 44. La mémoire de
  carte va plus haut (7 168 Mo au max, plus de 1 Go au-dessus de la ligne). C'est attendu avec `HELD_HOT`, qui fait revenir les
  textures à l'écran même quand la carte n'a pas de place. Il n'y a eu aucun manque de VRAM. Les textures dues restent nombreuses
  (22 000 en moyenne) : la file n'est pas plus courte. Faute de compteur dans le log, on ne sait pas combien de textures
  `HELD_HOT` a fait revenir.
- **Reflets** : la passe `RAYMISS_SKY` a bien tourné (« the reflections' sky scaled after the miss program, share=0.25 »). Aucun
  relevé visuel n'a été fait pendant la partie : il reste à vérifier à l'œil que les taches de couleur ont disparu des vitres et
  des carrosseries.
- **Transitions** : 0 copie périmée avec le nouveau compte. L'intro n'a pas donné les 65 faux avertissements de 16:05.
- **Ce qui limite cette partie** : elle est seule et courte, plusieurs réglages y changent ensemble, et il n'y a pas de relevé
  visuel. Le goulot reste le même : la RAM (21,3 Go engagés sur 16 Go) et les copies du thread d'envoi.

Le log et le relevé de mémoire restent hors du dépôt, dans `%LOCALAPPDATA%\victory\logs` :
`victory-nvidia-play-20261129-154741-11008.log` et `victory-mem-20261129-164741.csv` (référence :
`victory-nvidia-play-20261129-152010-27184.log` et `victory-mem-20261129-162009.csv`).
