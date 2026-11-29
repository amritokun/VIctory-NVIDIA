# Threads sur un 6 cœurs / 12 threads (Ryzen 5 9600X)

Hypothèse vérifiée : la couche fait tourner plus de threads occupés qu'il n'y a de cœurs physiques, et le
thread de soumission (`victory-submit`, celui qui limite l'image) perd du temps à cause d'eux.

Sources : le code (`crates/victory-gpu`, `crates/victory-hle`, `apps/victory/src/play.rs`), la PR #419
(ouverte, non fusionnée) et le log `victory-nvidia-play-20261128-021001-14692.log` (Series S, pool off,
8 min 26 s, médiane 17,8 fps, thread de soumission 64 ms/image).

## 1. Recensement

Priorités Windows : le processus tourne en classe « au-dessus de la normale » (base 10,
`VICTORY_PROCESS_PRIORITY`). Un thread à +1 = 11, +2 (« highest ») = 12, « time critical » = 15,
-1 = 9, -2 = 8. Aucun thread n'a d'affinité : sur un Ryzen sans E-cores, `cores.rs` ne demande rien
(tous les cœurs ont la même classe), donc **le thread de soumission peut tourner n'importe où, y
compris à côté d'un autre thread occupé sur le même cœur physique**.

| Thread / pool | Nombre sur 12 logiques | Comment le nombre est choisi | Priorité | Occupé |
|---|---|---|---|---|
| `victory-submit` (soumission) | 1 | fixe (`VICTORY_ASYNC_SUBMIT`) | +1 (11), ou `VICTORY_HELPER_PRIORITY` | chaque image : 43-77 ms |
| `victory-relay` (copie en retour) | 1 | fixe | +1 | chaque image : 13-24 ms d'atterrissage |
| `victory-heap-sync` (registres des tas) | 1 | fixe | +1 | chaque image : 13-16 ms |
| `victory-late-wait`, `victory-aside` | 1 + 1 | fixe | +1 | chaque image, court |
| `victory-list-*` (traduction, `VICTORY_THIN=1`) | **8** | constante, `VICTORY_THIN_THREADS` | **+1 avec le défaut du lanceur** (voir plus bas), sinon 0 | chaque image : **160-315 ms de CPU par image**, tous threads |
| `victory-wide-*` (rafraîchissements) | 4 | logiques × 3/8, 2-8, `VICTORY_WIDE_THREADS` | +1 | chaque image (5 760 des 6 369 vidages sur plusieurs threads) |
| `victory-land-*` | 2 (+ le relais) | logiques / 4, 1-4, `VICTORY_LAND_THREADS` | +1 | chaque image : ~6 ms tous threads |
| `victory-under-*` | 5 (+ l'appelant) | constante 6, `VICTORY_UNDER_THREADS` | +1 | chaque image, court |
| `dstorage N` | **12** | = logiques, `VICTORY_DSTORAGE_WORKERS` | -1 (9), `VICTORY_DSTORAGE_PRIORITY` | pendant le streaming (chargements, scènes qui arrivent) |
| `victory-pipelines-*` | 8 | logiques × 2/3, 2-16 (× 3/4 si peu de RAM), `VICTORY_PIPELINE_WORKERS` | « lowest » (8) | au chargement / cache froid ; en jeu presque rien (« 1 being made ») |
| `uploads ahead 0-1` | 2 | fixe | 0 | par à-coups |
| `victory-ahead`, `victory-picked` | 1 + 1 | fixe | -1 | par à-coups |
| map threads | 0 | `VICTORY_MAP_THREADS=1` (défaut du lanceur) | – | – |
| petits (card-clock, sample, timeline, menu, audio, manettes…) | ~10 | fixe | divers | presque rien |
| **Titre** : ~9 workers | ~9 | le titre | **« highest » +2 (12)** | chaque image |
| **Titre** : ~8 autres + 1 « time critical » | ~9 | le titre | jusqu'à 15 | une partie chaque image |

Les masques d'affinité du titre (relevés dans la PR #419 sur un Intel) : `0xFF` (processeurs 0-7),
`0x1F00` (8-12), `0x2000` (13). La couche les passe tels quels à Windows (#419 non fusionnée). Sur un
Ryzen, les processeurs 2n et 2n+1 sont les deux threads d'un même cœur : `0xFF` met les ~9 workers
« highest » du titre sur les **cœurs physiques 0 à 3**, `0x1F00` sur les cœurs 4-5, et le processeur 13
n'existe pas ici. Ce placement n'est pas vérifié sur ce PC (aucune trace des masques dans le log).

Point important trouvé dans le code : le lanceur met `VICTORY_HELPER_PRIORITY=1` par défaut
(`apps/victory/src/play.rs`). Ce réglage est appliqué par `cores::ask` à **tous** les threads qui
passent par `keep_*_on_fast_cores`, y compris les 8 threads qui traduisent les listes et les pools
`land`/`under`. Résultat : le thread de soumission (11) est **au même niveau que les 8 traducteurs**
(Windows les fait tourner chacun leur tour) et **sous les ~9 workers du titre** (12). Le commentaire de
`cores::helpers_raised` montre que l'intention était l'inverse : aides au-dessus, traducteurs à la
normale.

## 2. Verdict

Oui, il y a sursouscription, et elle touche le thread de soumission :

- Charge CPU par image (~55-60 ms) côté couche seule : soumission 45-65 + relais 15-25 + tas 14-16
  + traduction 160-315 + rafraîchissements, soit **4,5 à 7 processeurs logiques occupés en continu**,
  plus les ~9-10 workers du titre. Il y a plus de threads prêts que de processeurs : chaque cœur
  physique tourne avec ses deux threads SMT occupés.
- SMT AMD : deux threads sur un même cœur se partagent ses unités et son cache L1/L2. Un frère occupé
  ralentit le thread de soumission d'environ 20 à 40 % sur du code de copie et de hachage comme le
  sien. La priorité n'y change rien : un thread dstorage à -1 sur le frère ralentit quand même la
  soumission. Seuls moins de threads prêts au total libèrent le frère.
- Les pools dimensionnés sur les processeurs logiques ne sont **pas** les plus gênants en jeu :
  dstorage (12) n'est occupé que pendant le streaming, et à -1 ; les pipelines (8) sont à « lowest » et
  presque inactifs en jeu. Ceux qui pèsent à chaque image sont les 8 traducteurs (nombre constant,
  priorité montée par le défaut du lanceur), puis wide (4), land (3) et under (6).
- Le symptôme correspond : les threads du titre attendent la soumission aux presents (3 à 7 ms par image
  dans la fenêtre de 02:15).

## 3. Matrice de tests

Même exe pour toutes les parties, y compris la référence : celui construit ici (même code que la
v2026.11.27.9 plus `bench.py` et le nouveau réglage `VICTORY_SUBMIT_PRIORITY`, éteint par défaut).

```powershell
$exe = 'D:\VIctory-NVIDIA\.claude\worktrees\perf-threads-6-cores-24de25\target\release\victory.exe'
$game = 'D:\GTA6.Xbox.v1.0.2.1-CYBERLEEK\game_scarlett_master.exe'
```

Référence (R) :

```powershell
& $exe play $game --series-s --dlss quality --framegen 2 --set VICTORY_TEXTURE_POOL=0
```

Classées par gain attendu :

| # | Réglages ajoutés | Effet attendu | À surveiller |
|---|---|---|---|
| V1 | `VICTORY_HELPER_PRIORITY=on` | Les 8 traducteurs repassent à la normale (10) ; la soumission et ses aides restent à +1 (11). La soumission ne partage plus son tour avec eux. Gain attendu : thread de soumission −5 à −10 ms/image. | Que la soumission n'attende pas plus les listes traduites (« taking translated lists out of the line »). |
| V2 | V1 + `VICTORY_SUBMIT_PRIORITY=2` | La soumission seule passe à « highest » (12), au niveau des workers du titre. Effet attendu : moins d'attente « prêt mais pas lancé », surtout dans les zones chargées. | Le titre peut ralentir (ses workers cèdent des tours). Comparer fps et attente aux presents. |
| V3 | V1 + `VICTORY_THIN_THREADS=4` | 4 traducteurs au lieu de 8 : moins de threads prêts, des frères SMT libérés. | Le temps de traduction par image monte ; si la soumission attend les listes, c'est perdu. |
| V4 | V1 + `VICTORY_DSTORAGE_WORKERS=6 VICTORY_WIDE_THREADS=3 VICTORY_UNDER_THREADS=3` | Pools ramenés au nombre de cœurs physiques. Gain surtout dans les cutscenes et pendant le streaming ; faible en jeu calme. | Chargements un peu plus longs ; rafraîchissements (`refreshes ms`) qui montent. |

Commandes :

```powershell
& $exe play $game --series-s --dlss quality --framegen 2 --set VICTORY_TEXTURE_POOL=0 --set VICTORY_HELPER_PRIORITY=on
```

```powershell
& $exe play $game --series-s --dlss quality --framegen 2 --set VICTORY_TEXTURE_POOL=0 --set VICTORY_HELPER_PRIORITY=on --set VICTORY_SUBMIT_PRIORITY=2
```

```powershell
& $exe play $game --series-s --dlss quality --framegen 2 --set VICTORY_TEXTURE_POOL=0 --set VICTORY_HELPER_PRIORITY=on --set VICTORY_THIN_THREADS=4
```

```powershell
& $exe play $game --series-s --dlss quality --framegen 2 --set VICTORY_TEXTURE_POOL=0 --set VICTORY_HELPER_PRIORITY=on --set VICTORY_DSTORAGE_WORKERS=6 --set VICTORY_WIDE_THREADS=3 --set VICTORY_UNDER_THREADS=3
```

Comparer ensuite avec :

```powershell
python -I scripts/bench.py --last 5
```

Lignes à lire : fps médiane, `submit thread ms/frame`, `refreshes ms`, et dans le log la ligne
`VICTORY_ASYNC_SUBMIT` (« threads of the title waited … ms at presents »). Même trajet, au moins 5 min
chacune. `VICTORY_SUBMIT_PRIORITY=2` ne marche qu'avec l'exe construit ici (ignoré par la v2026.11.27.9).
`VICTORY_HELPER_PRIORITY=on` : toute valeur autre qu'un nombre ou `0` donne le comportement prévu
(aides montées, traducteurs à la normale).

## 4. Nouveau réglage et cible du build

- `VICTORY_SUBMIT_PRIORITY=<-2..2 | 15>` (`crates/victory-gpu/src/queue/behind.rs`) : priorité du seul
  thread de soumission, appliquée après les autres réglages. Absent ou invalide : rien ne change. Test
  unitaire `the_submitting_threads_priority_is_a_thread_priority_or_nothing`.
- Cible CPU : **le build release vise x86-64 de base (SSE2), pas AVX2 / x86-64-v3.** `.cargo/config.toml`
  ne contient qu'un alias, `[profile.release]` seulement `debug = "line-tables-only"` (ni `lto`, ni
  `codegen-units = 1`), et le CI ne fait que clippy. Quelques chemins utilisent AVX2 avec une détection
  à l'exécution (`host/torn.rs`, `safecopy.rs`, `shadow.rs`, `indirect.rs`) ; le reste (hachage,
  détuilage, copies en Rust) n'utilise pas AVX2. Un build `-C target-cpu=x86-64-v3` est à mesurer à
  part : il ne se teste pas avec `--set`.

Pas fait : la PR #419 (affinités du titre) reste ouverte, et elle ne change rien sur un Ryzen. Aucun
réglage ne place le thread de soumission seul sur un cœur physique avec son frère libre : il faudrait
des CPU sets pour la couche et le titre, ce n'est pas un petit changement.
