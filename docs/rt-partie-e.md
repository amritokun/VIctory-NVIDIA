# Partie E : les draws « ray-tracing builder off », ce qu'ils sont et ce qui manque à l'écran

Log : `victory-nvidia-play-20261129-103901-3256.log` (perf/integration-4, Series S, RTX 5060 8 Go,
Ryzen 5 9600X). Sources : `crates/victory-gpu/src/pipeline.rs` (`Builder`), `pipeline/make.rs`
(`left_out`), `ambient.rs`, `docs/fork-ray-tracing.md`, `docs/findings.md`.

## 1. Ce que sont ces passes, et ce qui manque à l'écran

**Les 4 450 abandons par image ne sont pas des passes qui dessinent.** « ray-tracing builder off »
compte les dispatches compute du constructeur de structures du titre (`XboxBvhBuilder.dll`,
52 programmes). Ils déballent les structures statiques livrées avec les données et construisent
ou recalent les structures dynamiques, chaque image. Ils n'écrivent aucune image. Dans une
nouvelle zone, ils déballent les structures de cette zone : c'est pourquoi le compte monte (déjà
mesuré : 700 à 1 040 par image pendant les premières minutes, puis 180 à 280).

Les passes qui lancent des rayons sont du compute ordinaire, traduit, et **elles tournent**. Sans
structures, chaque rayon rate. Résultat par effet :

| Effet tracé par le titre | Ce que donne un rayon qui rate | À l'écran |
|---|---|---|
| Lumière indirecte (sondes d'écran, rebonds) | la lumière du ciel dehors, rien dedans | intérieurs et côtés à l'ombre noirs, **sauf la doublure `VICTORY_AMBIENT`** (le lanceur met 0.8), qui recalcule une estimation à partir de l'image |
| Reflets | le ciel (cube maps, `CS_RayMiss`) ; le screen-space réécrit ce qu'il trouve | reflets du ciel là où il n'y a rien à l'écran ; `VICTORY_AMBIENT_SPECULAR=1` (lanceur) les ramène à l'estimation |
| Ombres tracées des lampes et du soleil | rien ne bloque : éclairé | ombres manquantes, objets qui « flottent » ; c'est déjà la valeur neutre « pas d'ombre » |
| Occlusion tracée | rien ne bloque : AO = 1 | pas d'assombrissement des coins hors du pli de la doublure (`VICTORY_AMBIENT_SHADE`) |

« pipeline left out on purpose » (4 à 5 par image, plus les ~790 indirects « left out ») :
`CS_RaytracingResolve` ombre les **impacts** des rayons. Sans structures il n'y a aucun impact.
Ces dispatches sont indirects, avec un nombre de groupes pris des impacts. Les laisser de côté
revient donc à les lancer avec zéro groupe : rien ne manque de leur fait.

**Conclusion pour le point 1 :** aucune passe abandonnée ne laisse une texture vide « comme une
texture pas affichée ». Le repli « valeur neutre » demandé existe déjà de fait : un rayon qui rate
vaut « pas d'ombre » et « AO = 1 », et la lumière indirecte est remplacée par `ambient.rs`. Je
n'ai donc pas ajouté de remplissage : il écrirait ce qui est déjà là.

Les objets et textures absents ont plus probablement une autre cause, visible dans ce log :
« textures picked by index: the card has no room for more; they wait », sur une carte de 8 Go
avec le pool coupé. C'est la file des textures (`resource.rs`, l'autre agent).

## 2. Pourquoi le builder est coupé, et ce qu'il coûterait ici

Il ne tourne qu'avec `VICTORY_BVH_BUILDER=1`. Le commentaire de `pipeline.rs` dit pourquoi : il
reste coupé tant qu'une partie n'a pas montré le constructeur entier et la mémoire du titre par
adresse marchant sur une carte. Ses étapes tournent toutes ou aucune. Une étape lancée sur ce
qu'une étape abandonnée n'a pas écrit écrase les objets voisins du titre (run 98 : le titre est
mort en une seconde).

Ce qu'il a coûté quand on l'a mesuré (`docs/findings.md`, Ryzen 9 9950X3D 16 cœurs, RTX 5080
16 Go) :
- 35 → 23,5 fps ;
- thread d'envoi de 26,5 à 44,4 ms par image ;
- les trois premières minutes à 1-4 fps ;
- une image **plus cassée** qu'avant (lumière brûlée, taches noires), parce que les structures
  dynamiques se chevauchent. Ce trou, connu, est toujours ouvert.

Sur une Radeon RX 7900 XTX, il coûtait ~40 ms de carte par image.

Estimation ici :
- **CPU** : le surcoût est sur le thread d'envoi et l'atterrissage. Il passe déjà 54 ms : compter
  70 ms ou plus, et moins de cœurs pour les threads d'atterrissage. 18 fps deviendraient environ
  12.
- **VRAM** : la mémoire du titre par adresse tient 1,5 Go en 25 arènes, avec leurs copies hôtes,
  sur une carte déjà à ~5,2 Go utilisés sur ~6,5 Go de budget. Gros risque de retrouver le
  out-of-VRAM que `VICTORY_TEXTURE_POOL=0` avait fait disparaître.

**Verdict : ne pas l'activer sur ce PC.** Il coûte cher, et l'image est pire tant que le
chevauchement des structures n'est pas réglé. Pour qui veut quand même essayer, la ligne est
`--set VICTORY_BVH_BUILDER=1`. La couche coupe alors la doublure `VICTORY_AMBIENT` (« off while the builder runs »).

## 3. Les 146 « binding failed »

Tous dans une seule minute (10:51:56 à 10:52:53, 6 lignes fps sur 164). Juste avant, deux
messages : « no free dynamic descriptor slots: a table is not made » (n=6), puis « a draw whose
descriptor table found no free slots is dropped ».

La cause : le tas de vues de l'hôte est plafonné à 1 000 000 sur NVIDIA, alors que le titre en
déclare 1 245 184. Les tables refaites par draw prennent alors une zone fixe de 2^18
(`descriptor::host::DYNAMIC`, 262 144 slots) dans les places du titre. Sur NVIDIA,
`VICTORY_DYNAMIC_SLOTS` ne s'applique pas (`dynamic_slots` rend `DYNAMIC` quand le plafond vaut
`PORTABLE_VIEWS`). Dans un endroit chargé, une image et la précédente ont tenu plus de 262 144
slots.

Corrigeable ? Pas sans risque :
- agrandir la zone dynamique prend des places au titre, dont la plus haute vue tourne autour de
  720 000, sur 737 855 restantes ;
- rendre les slots plus tôt touche au cycle de vie des listes.

Pour 146 draws par image pendant une minute sur 75, je ne propose pas de correctif. Un réglage
`VICTORY_DYNAMIC_SLOTS` valable aussi sur NVIDIA (par exemple 280 000) serait un essai simple,
dans `descriptor/host.rs` : à décider.

## 4. Ce que change la release v2026.11.29.01 (829188e9)

Écrit au report sur `port/pipeline` (base 3e9a35f2).

- **Le builder peut maintenant tourner sur NVIDIA.** Avant `b4e8a757`, trois de ses programmes
  (wave64) ne se traduisaient pas sur des vagues de 32. Le builder restait donc coupé
  (« missing=3 ») même avec `VICTORY_BVH_BUILDER=1`, et les mesures RTX 5080 de
  `docs/findings.md` datent d'avant ce correctif. Le README de main le résume : les draws
  abandonnés pour lui passent de milliers par image à un.
- **Le chevauchement des structures dynamiques**, qui rendait l'image pire avec le builder, est
  traité par `801070ae` (#689). Les tailles compactées sont répondues à l'appel du builder
  (`VICTORY_BVH_SIZE_ANSWER`, actif dès que le builder l'est).
- **Il reste optionnel** : `VICTORY_BVH_BUILDER=1`, éteint par défaut.

Ce qui change dans mes conclusions :
- L'argument « l'image est pire avec le builder » n'est plus établi. Il date d'avant ces deux
  correctifs.
- Le coût sur ce PC reste à mesurer. L'estimation du point 2 (thread d'envoi +15 à 20 ms,
  ~1,5 Go de mémoire du titre par adresse sur une carte de 8 Go) n'a pas été remesurée sur
  main.
- Verdict révisé : **une partie de test vaut la peine**, sur un trajet court, avec
  `--set VICTORY_BVH_BUILDER=1`. À surveiller : out-of-VRAM, « submit thread ms/frame », et la
  ligne des abandons par cause (« ray-tracing builder off » doit tomber vers 0). Si la VRAM
  tient, l'image gagne les ombres tracées, la lumière indirecte et les reflets du titre, et la
  doublure `VICTORY_AMBIENT` s'efface d'elle-même.
- Les zones dynamiques des tas de vues sont aussi revues sur main (`dynamic_slots_for`,
  `unparked_room` dans `draw.rs`). La proposition du point 3 est donc caduque : il faut une
  nouvelle partie pour voir s'il reste des « binding failed ».
