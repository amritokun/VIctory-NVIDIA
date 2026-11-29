# Outils de benchmark VIctory

Les scripts comparent des sessions de `victory play` sous Windows. Ils utilisent PowerShell et Python 3.10 ou plus récent. Conservez l’exécutable du jeu, les journaux et les relevés CSV hors du dépôt.

## Comparer des sessions existantes

```powershell
python -I scripts/bench.py --last 2
python -I scripts/bench.py 'C:\Bench\reference.log' 'C:\Bench\variante.log'
python -I scripts/bench.py --self-test
```

`--last` sélectionne les journaux les plus récents dans `%LOCALAPPDATA%\victory\logs`. Le tableau résume notamment les FPS, le coût du thread d’envoi, la VRAM et les erreurs selon les champs présents dans les journaux. Le parseur prend en charge les lignes de la version v2026.11.29.01 et les formats antérieurs couverts par son autotest.

## Lancer deux variantes

```powershell
$victory = 'C:\Bench\victory.exe'
$jeu = 'C:\Jeu\game.exe'
.\scripts\bench-run.ps1 -Exe $victory -Game $jeu -Minutes 8 -Variants 'reference=', 'helpers=VICTORY_HELPER_PRIORITY=on'
```

Le script lance, chronomètre et ferme chaque session avant d’en comparer les journaux. Chargez la même sauvegarde et jouez le même parcours pour chaque variante. `-Play` permet de changer les options communes de lancement. Fermez les sessions VIctory ouvertes avant de démarrer.

## Relever la mémoire du processus

Lancez `.\scripts\mem-watch.ps1` dans une autre fenêtre PowerShell avant le jeu. Le script relève la mémoire privée, le jeu de travail et la RAM libre toutes les cinq secondes. Il écrit le CSV dans `%LOCALAPPDATA%\victory\logs` et s’arrête environ trente secondes après la fermeture du dernier processus VIctory.
