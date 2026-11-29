# Textures lentes, grises ou fausses dans la partie H (29/11/2026)

Lu dans le log de H (`docs/logs/victory-nvidia-play-20261129-115844-29880.log.gz`, v2026.11.29.01 + PR, RTX 5060 8 Go,
`--series-s --dlss quality --framegen 2`). Pas de manque de VRAM, pas de mauvais format ni swizzle relevé.

## Ce qui se passe

1. **La passe des textures prises par index est limitée par son temps, pas par la place.** Chaque passe s'arrête à
   son temps (`VICTORY_TEXSPK_PASS_MS=8` : « 146 stopped at their time » sur 146 passes, toutes les 5 s). Elle sert
   ~1 500 à 2 400 slots et ~400 téléversements par 5 s, pour **12 780 slots dus sur 15 388** à la fin (le plus vieux
   écrit il y a 9 348 images). « held back for room » vaut presque toujours 0 : les premiers téléversements au-dessus de
   la ligne sont tous admis. Le temps part en création et résidence des copies hôte (~930 ms / 5 s), en vues (~560 ms) et
   ~600 ms avant la boucle pour prendre les slots dus. Le jeu tourne à ~13 images/s, donc ~13 passes de 8 ms par seconde.
2. **Ordre de service.** Les slots déjà regardés (mémoire absente, ~500 par 5 s) passent avant les textures que les
   shaders échantillonnent : avec ~30 slots par passe, l'écran attend derrière des re-vérifications.
3. **La VRAM n'est jamais rendue.** La file dit « no room, new textures wait » dès la 1re minute (6,4 à 7,0 Go comptés
   pour une ligne de ~5,7-6,0 Go). L'éviction des slots (`VICTORY_SLOT_EVICT=1`) a libéré **0 texture en 12 min** :
   ce jeu lit toutes ses textures par index, et avec `VICTORY_SAMPLED_EVICT=0` (coupé le 28/11 pour le feuillage qui
   clignotait) elles sont toutes « not to be taken ». Les marques disent pourtant que **~930 Mo** d'entre elles
   n'ont été lues par aucun shader dans le temps d'inactivité. Sans place, la passe garde aussi son plafond de base :
   le rattrapage (×3 en temps et en octets) ne s'active qu'avec de la place.
4. **Gris et fausses textures.** Un slot qui attend montre le gris neutre (c9c53541) ; un slot réécrit avec une autre
   texture garde l'ancienne en attendant (`VICTORY_KEEP_SHOWN` : 259 081 fois) : c'est la « mauvaise texture » visible,
   jusqu'à ce que la passe arrive au slot, parfois des minutes plus tard. 200 avertissements « changed after its upload
   with nothing to tell of it » : ceux-là sont re-téléversés, pas laissés faux.

## Correctifs (éteints par défaut)

- `VICTORY_DUE_HOT_FIRST=1` (`descriptor/host.rs`, `Due::ordered`) : les slots échantillonnés récemment
  (`VICTORY_SAMPLED_MARKS=1`) passent avant les slots déjà regardés.
- `VICTORY_COLD_EVICT_S=<s>` (`resource.rs`, `slot_evict`; 10 à 110 s) : l'éviction prend aussi les textures prises
  par index qu'aucun shader n'a lues depuis `<s>` secondes (au lieu de 4-15 s pour `SAMPLED_EVICT`), pour rendre la
  place sans faire clignoter ce qui est lu de temps en temps. Une texture revenue est protégée 60 s ; un slot relu est
  remis dans la file et, avec `DUE_HOT_FIRST`, servi en premier.

Non fait : relever `VICTORY_TEXSPK_PASS_MS` (dans `draw.rs`, se règle déjà par l'environnement).
