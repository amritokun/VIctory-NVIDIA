# « HERO LEAD » et « changed after its upload » dans la partie du 30/11/2026 à 00:29 (exe 37bce66)

Log : `victory-nvidia-play-20261129-232904-27812.log` (chez l'utilisateur, hors du dépôt).

## HERO LEAD : de la mémoire réutilisée, pas une copie manquée

`texture::placed_in_host_written` (appelé par `resource::texture_at` quand une vue placée crée sa ressource) signale
une vue posée dans la mémoire d'une texture où l'hôte a copié (`HOST_WRITTEN_AT`). Les cas où la vue *est* la
texture copiée sont déjà traités avant ce point :
- même mise en page : `texture_at` rend la texture copiée (`host_written_like`, `VICTORY_PLACED_COPIED`) ;
- même taille et même taille de bloc, autre format : niveaux recopiés sur le GPU (`host_written_block_like`, `seed_later`).

Les deux lignes de la partie ne sont ni l'un ni l'autre :
1. une cubemap BC6H 512×512, 6 faces, 10 niveaux, au début d'une BC7 1024×1024, 1 face, 9 niveaux : même bloc de
   16 octets, mais rien d'autre en commun ;
2. une BC1 (blocs de 8 octets) 20 Kio plus loin dans une BC3 (16 octets).

Ce sont d'autres textures, posées dans une mémoire que le titre a réutilisée. Les remplir depuis la texture copiée
afficherait les anciens texels lus dans un autre format : le correctif proposé (copie GPU texture → buffer →
texture) serait faux ici, je ne l'ai pas fait. Les remplir depuis la mémoire du titre est juste, si le titre l'a
remplie lui-même. L'entrée reste dans `HOST_WRITTEN_AT` parce que les textures faites pour des vues vivent toute la
partie et ne passent jamais par `forget`.

Le vrai risque est ailleurs : tant que l'entrée reste, une vue future de la même mise en page que l'ancienne
texture, à cette adresse (un pool de streaming à emplacements fixes), est renvoyée vers l'ancienne copie et montre
la mauvaise texture. `VICTORY_HOST_WRITTEN_REUSE=1` (éteint par défaut) oublie l'adresse dès qu'une vue d'une autre
mise en page la réutilise : autre taille de bloc, autre nombre de faces, ou d'autres dimensions au début. Une vue
plus loin, de même bloc et de mêmes faces, peut être un de ses niveaux : elle n'est pas prise pour une réutilisation.

## Les 30 « changed after its upload » : le titre écrit sa mémoire, pas une copie GPU

Une copie GPU va dans la texture hôte et ne touche jamais la mémoire du titre. Une seule relecture (`texback`) dans
la partie. Ces 30 lignes sont donc des écritures du titre (CPU ou DMA) dans la mémoire de textures déjà envoyées,
que la nouvelle vérification de la passe retrouve (empreinte de 48 Kio) :
- 19 à l'entrée dans le monde, 4 à 17 images après l'envoi, sur des textures dont les pages sont aussi montrées
  ailleurs (`blocks_shown_elsewhere` jusqu'à 127) : le titre les peint par une autre vue ;
- 11 vers 23:34 sur deux textures de 55 Kio (0x95d580000, 0x95d600000), réécrites toutes les ~13 images.

C'est le cas que `VICTORY_PAINTED_EVERY=<images>` traite déjà (`draw.rs`), et il n'était pas réglé dans cette
partie. À essayer : `VICTORY_PAINTED_EVERY=4`.
