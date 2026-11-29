# Pourquoi les remises à jour coûtent 3 fois plus en H qu'en G

Partie G : log `20261129-113247-26028` (.03 + nos branches). Partie H : capture locale `victory-nvidia-play-20261129-115844-29880.log`
(v2026.11.29.01 + la PR). Moyennes sur les lignes du jeu (thread d'envoi au-dessus de 5 ms par image).

| Par image | G | H |
|---|---|---|
| Thread d'envoi, ms | 45,3 | 95,8 |
| dont remises à jour (attente des passes) | 20,7 | 48,5 |
| dont copies dans la mémoire de la carte | 5,0 | 13,5 |
| Remises à jour vues / sans rien de neuf | 6 676 / 5 771 | 8 875 / 7 836 |
| Vérifications « rien de neuf », tous threads | 4,8 ms | **0,5 ms** |
| Vraies copies, tous threads | 1 020 en 36 ms | 1 145 en **144 ms** |
| Coût d'une vraie copie | 35 µs | **126 µs** |
| Octets copiés (ligne fps) | 40 Mo | **65 Mo** |
| Débit des copies | 1,63 Mo/ms | 1,32 Mo/ms |
| Copies hôte de la mémoire du titre | 4 314 | 5 163 |
| Fenêtres hors buffers laissées à la soumission | 979 | 2 445 |
| Privé moyen / RAM libre moyenne (`mem-watch.ps1`) | 13,4 Go / 1,8 Go | 18,5 Go / 0,7 Go |

## Cause

- **Ce n'est pas l'absence de #614.** Le chemin `nothing_new` de v2026.11.29.01 (`watch::nothing_new_single`, notes lues sans
  verrou) est déjà dix fois moins cher que celui de G (0,5 contre 4,8 ms). `VICTORY_NEW_BATCH` (`nothing_new_all`) n'est mis
  dans aucune des deux parties.
- **Ce sont les vraies copies : 4 fois plus de temps pour 12 % de copies en plus.** Deux causes s'additionnent :
  1. **+62 % d'octets (40 à 65 Mo par image)**, avec 850 copies hôte et 1 470 fenêtres de plus par image. H est la seule partie
     avec `VICTORY_WINDOW_KB=1024 VICTORY_WINDOW_TAILS=1`, que `scripts/play-foxhound.ps1` de v2026.11.29.01 met d'office sur
     un PC de 16 Go. Sur la grille de 1 Mo, la même mémoire se trouve dans plusieurs fenêtres, chacune remise à jour à part, et
     une queue plus longue est un nouveau buffer rempli en entier (`shadow.rs`, `tails`, `fine`).
  2. **Un débit 19 % plus bas** : 5 Go de privé en plus pour le même working set (5,7 Go), et 0,7 Go de RAM libre. Les copies
     touchent des pages sorties vers le fichier d'échange. Ce privé en plus ne vient pas des copies hôte (3,45 contre 3,48 Go) :
     c'est le travail de l'agent RAM.
- **Le thread d'envoi fait lui-même la fin de chaque passe.** Dans `Batch::flush_all`, il attend les threads larges, et il
  copie seul quand il reste moins de 4 copies. À 126 µs la copie, chaque passe pèse plus lourd.

## Ce qu'il faut mesurer pour trancher entre 1 et 2

Une partie H avec `-More @{VICTORY_WINDOW_KB='4096'; VICTORY_WINDOW_TAILS='0'}`. Si « refreshes » revient vers 20 ms et la
ligne fps vers 40 Mo, la cause 1 domine.

## Le correctif de ce côté

`VICTORY_REFRESH_BESIDE=1` (éteint par défaut, `host.rs`) : les copies d'une passe partent sur les threads gardés, et le thread
d'envoi continue ses étapes. Il ne les attend qu'au moment où l'ordre l'exige :

- avant d'écrire la mémoire du titre sur une page de 64 Kio que lit une copie en cours (copie du titre, `Placed`), et avant tout
  `Run`, `Host` ou plan, dont on ne sait pas ce qu'ils lisent ;
- avant que des shaders reçoivent une copie en cours (`GpuWrite`) ;
- avant la passe suivante, et à la fin des étapes, avant les instantanés, les copies vers la carte et l'envoi des listes.

Il reste toujours au plus une passe en cours. Ligne de log : `refreshes beside the submitting thread per frame
(VICTORY_REFRESH_BESIDE=1)`.
