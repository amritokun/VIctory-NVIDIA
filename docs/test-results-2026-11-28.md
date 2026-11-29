# Résultats des tests du 28/11/2026 (RTX 5060 8 Go, Ryzen 5 9600X)

Les six parties du [plan de test](test-plan-2026-11-28.md) ont été lancées par `scripts/bench-run.ps1`, de 12 h 07 à 13 h 10, avec les
options `--series-s --dlss quality --framegen 2`.

## À lire avant les chiffres : les parties n'ont pas montré la même scène

| # | Partie | Ce qui s'est passé à l'écran |
|---|---|---|
| 1 | `base` | Jouée par l'utilisateur (sauvegarde, puis trajet) |
| 2 | `pr614` | Jouée par l'utilisateur au début ; il est parti pendant la partie |
| 3 | `helper` | Personne aux commandes : Entrée au menu, puis la cinématique d'introduction sans rien toucher |
| 4 | `lazy501` | Comme la partie 3 : Entrée une fois, puis la cinématique d'introduction |
| 5 | `ahead` | Jamais entrée en jeu : restée sur « Sélecteur de profil / Player A ». La Xbox Game Bar était passée devant le jeu et recevait les touches |
| 6 | `submitprio` | Jamais entrée en jeu, pour la même raison |

Conséquences :

- **Seule la comparaison 3 → 4 (#501) est valable** : même scène, même façon d'y arriver.
- Les parties 1 et 2 d'un côté, 3 et 4 de l'autre, ne se comparent pas : le trajet joué et la cinématique ne chargent pas autant
  la machine. La baisse du thread d'envoi de 62 à 31 ms entre les parties 2 et 3 vient en grande partie du changement de scène, et on ne
  sait pas quelle part revient à `VICTORY_HELPER_PRIORITY=on`.
- Les parties 5 et 6 n'ont rien mesuré : 0 ligne « monde » et un thread d'envoi à 0,2 ms. Leurs 24 600 lignes `ERROR` sont toutes le
  même message de Streamline (`getRefreshRate: Window handle … is not a valid window`), sans gravité.
- Pendant la partie 5, un second `victory.exe` sans arguments a été lancé à 12 h 57 par l'outil de contrôle d'écran de Claude. Il a été
  arrêté environ 30 s plus tard. Il n'a pas écrit de log et n'a pas fermé le jeu mesuré.
- La mesure 1 → 2 (#614) est faite sur le trajet joué, mais l'utilisateur est parti pendant la partie 2. Les deux parties ne couvrent
  donc pas tout à fait le même trajet.

Le prochain banc gagnerait à utiliser la cinématique d'introduction pour toutes les parties : elle est la même à chaque fois et ne
demande qu'un appui sur Entrée, une fois le menu affiché (environ 2 min 30 après le lancement).

## Le tableau (`python -I scripts/bench.py` sur les 6 logs)

| | base | pr614 | helper | lazy501 | ahead | submitprio |
|---|---|---|---|---|---|---|
| log | 20261128-111232-15272 | 20261128-112358-14660 | 20261128-113324-14612 | 20261128-114248-26360 | 20261128-115213-27520 | 20261128-120136-19536 |
| scène | jouée | jouée, puis personne | cinématique | cinématique | écran de profil | écran de profil |
| length (min:s) | 9:00 | 9:01 | 8:59 | 9:00 | 8:59 | 8:59 |
| end | cut off | cut off | cut off | cut off | cut off | cut off |
| ERROR lines | 567 | 980 | 1150 | 1381 | 24657 | 24534 |
| stale copies (VICTORY_REFRESH_CHECK) | 0 | 0 | 0 | 0 | 0 | 0 |
| out of VRAM (first at) | 0 (-) | 0 (-) | 0 (-) | 0 (-) | 0 (-) | 0 (-) |
| DLSS failing lines | 0 / 464 | 0 / 460 | 0 / 499 | 0 / 502 | 0 / 535 | 0 / 536 |
| world 5 s lines (>= 2000 draws) | 76 | 72 | 54 | 58 | 0 | 0 |
| fps p10 / median / p90 | 2.9 / 16.9 / 24.0 | 3.6 / 18.4 / 23.5 | 10.7 / 19.3 / 22.0 | 12.7 / 22.7 / 23.5 | - / - / - | - / - / - |
| ms/frame mean | 132 | 117 | 75 | 50 | - | - |
|   copies ms (world) | 35.5 | 27.6 | 22.8 | 18.2 | - | - |
|   on the GPU ms (world) | 12.6 | 4.6 | 4.7 | 7.5 | - | - |
| draws dropped, no pipeline (world) | 1022 | 907 | 555 | 469 | - | - |
| submit thread ms/frame | 64.6 | 62.3 | 31.0 | 31.0 | 0.2 | 0.2 |
|   list steps ms | 35.8 | 33.8 | 14.9 | 15.6 | 0.0 | 0.0 |
|   refreshes ms | 26.7 | 25.5 | 10.9 | 10.7 | 0.0 | 0.0 |
| card memory in use MB mean / max | 5381 / 6163 | 5254 / 6027 | 3706 / 5740 | 4023 / 5708 | 1259 / 1261 | 1267 / 1270 |
|   budget MB mean / queue line MB mean | 6714 / 5371 | 6711 / 5369 | 6842 / 5473 | 6823 / 5458 | 7127 / 5701 | 7127 / 5701 |
|   kept for render targets MB mean | 1842 | 1876 | 2268 | 2187 | 2862 | 2862 |
| texture queue full (no room) | 89 / 98 | 89 / 98 | 59 / 103 | 67 / 103 | 0 / 107 | 0 / 107 |
| textures due mean / max | 4344 / 19674 | 5331 / 21758 | 2804 / 21804 | 3721 / 21357 | 0 / 0 | 0 / 1 |
| frame gen: presents on / frames shown per s | 14.6 / 26.8 | 14.7 / 27.2 | 10.0 / 17.8 | 13.0 / 13.0 | 0.0 / 0.0 | 0.0 / 0.0 |

`end = cut off` est normal : le script ferme la fenêtre au bout de 8 min, et le jeu, qui ne se fermait pas dans les 60 s, a été arrêté
de force à chaque partie. Le thread d'envoi ne donne pas de colonne « copies » séparée dans `bench.py` : la ligne « copies ms (world) »
est le temps des copies de l'image entière.

## Partie par partie, par rapport à la précédente

| Changement | fps médiane | fps p10 | Thread d'envoi | Remises à jour | Copies | Manque de VRAM | Copies périmées | Fin | Comparaison valable ? |
|---|---|---|---|---|---|---|---|---|---|
| 1 `base` (référence) | 16,9 | 2,9 | 64,6 ms | 26,7 ms | 35,5 ms | 0 | 0 | coupée | — |
| 2 `pr614` | +1,5 | +0,7 | −2,3 ms | −1,2 ms | −7,9 ms | 0 | 0 | coupée | À moitié : même trajet au début, puis personne aux commandes |
| 3 `helper` | +0,9 | +7,1 | −31,3 ms | −14,6 ms | −4,8 ms | 0 | 0 | coupée | **Non** : on passe du trajet joué à la cinématique |
| 4 `lazy501` | **+3,4** | **+2,0** | 0,0 ms | −0,2 ms | −4,6 ms | 0 | 0 | coupée | **Oui** : même cinématique |
| 5 `ahead` | — | — | — | — | — | 0 | 0 | coupée | Non : jamais en jeu |
| 6 `submitprio` | — | — | — | — | — | 0 | 0 | coupée | Non : jamais en jeu |

Ce qu'on observe à l'écran et dans le log :

- **Partie 4 (`lazy501`)** : une capture en pleine cinématique (personnages animés, contre-jour à travers une vitre grillagée) ne montre
  aucun défaut. L'utilisateur n'a rien vu de cette partie, et l'eau et les reflets n'apparaissent pas dans cette scène. Le temps GPU passe
  de 4,7 à 7,5 ms, ce qui reste loin du thread d'envoi (31 ms). La génération d'images affiche autant d'images qu'elle reçoit de
  présentations (13,0 / 13,0, contre 10,0 / 17,8 dans la partie 3) : c'est à regarder, mais ce n'est pas expliqué ici.
- **Partie 5 (`ahead`)** : `stale copies = 0`, mais avec environ une copie remise à jour par image sur un écran fixe. Le test de copies
  périmées n'a donc rien prouvé. On n'a pas pu vérifier non plus s'il y avait des clignotements.
- Aucune partie n'a planté, manqué de VRAM ou eu un échec de DLSS.

## Verdict, avec la règle du plan

La règle : on garde un changement s'il fait gagner au moins 1 fps de médiane ou au moins 3 ms sur le thread d'envoi, sans plantage, sans
copie périmée et sans défaut visible.

| Changement | Verdict |
|---|---|
| #614 (remises à jour sans verrou) | **Pas tranché.** +1,5 fps de médiane mais −2,3 ms seulement, et la mesure est faussée par le départ de l'utilisateur. À refaire sur la cinématique. |
| `VICTORY_HELPER_PRIORITY=on` | **Pas tranché.** Le changement de scène empêche toute conclusion. |
| #501 (`VICTORY_LAZY_COMPARE_MB=64 VICTORY_LAZY_NARROW=1`) | **Gagne d'après la règle** : +3,4 fps de médiane, sans plantage, sans manque de VRAM et sans défaut visible sur la capture. Le thread d'envoi ne change pas, donc le gain vient des copies (−4,6 ms). Il reste à vérifier à l'œil l'eau, les reflets et l'image en retard que le plan signale, sur le trajet joué. |
| `VICTORY_REFRESH_AT_SUBMIT` | **Pas mesuré** : jamais en jeu. |
| `VICTORY_SUBMIT_PRIORITY=2` | **Pas mesuré** : jamais en jeu. |

## Ce qu'il faut proposer

- `pr/texture-pool-off-8gb` : reste proposable pour la raison déjà connue avant ces tests (plus de plantage par manque de VRAM sur 8 Go).
  Les 6 parties d'aujourd'hui confirment 0 manque de VRAM, mais avec le pool coupé dans toutes, elles n'ajoutent pas de comparaison.
- `pr/helper-priority`, `pr/submit-priority`, `perf/refresh-at-submit` : **à ne pas proposer pour l'instant**, faute de mesure valable.
- #501 : un commentaire avec les chiffres de la comparaison 3 → 4 (texte ci-dessous).
- #614 : pas de commentaire tant qu'on n'a pas de mesure propre.

Rien n'a été poussé, ouvert ni commenté. Chaque action attend le oui explicite de l'utilisateur, une à la fois.

### Brouillon de commentaire pour #501

> Measured on an RTX 5060 8 GB / Ryzen 5 9600X, v2026.11.27.10 + #614 + `VICTORY_HELPER_PRIORITY=on`, `--series-s --dlss quality
> --framegen 2`, texture pool off. Two 8-minute runs of the opening cutscene with no input, the only difference being
> `VICTORY_LAZY_COMPARE_MB=64 VICTORY_LAZY_NARROW=1`:
>
> | | off | on |
> |---|---|---|
> | fps p10 / median / p90 | 10.7 / 19.3 / 22.0 | 12.7 / 22.7 / 23.5 |
> | copies ms/frame (world) | 22.8 | 18.2 |
> | submitting thread ms/frame | 31.0 | 31.0 |
> | GPU ms/frame | 4.7 | 7.5 |
> | crash / out of VRAM / DLSS failures | none | none |
>
> No visible defect on a mid-cutscene capture (animated characters, backlight through a window). Water and reflections were not in
> that scene, so the "about 2 frames late" case is not checked yet. One run each, so treat the numbers as a first data point.

## À refaire

Refaire `base`, `pr614`, `helper`, `ahead` et `submitprio` sur la cinématique d'introduction, en gardant `lazy501` d'aujourd'hui comme
point de comparaison, avec quelqu'un à proximité pour fermer la Game Bar si elle passe devant le jeu.

Remarque sur la commande du plan : passée par `powershell -File`, la liste `-Variants` est découpée en arguments séparés, et le script
s'arrête sur le paramètre `-Pause`. Les parties ont été lancées en appelant le script dans la même session
(`& .\scripts\bench-run.ps1 ... -Variants ...`).
