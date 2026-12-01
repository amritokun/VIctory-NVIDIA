"""Résume une ou plusieurs sessions à partir de leurs journaux (%LOCALAPPDATA%\\victory\\logs\\foxhound-*.log) :
images par seconde et ce que coûte chaque image (préparation, copies, recopie), pour comparer deux réglages sur la
même partie du jeu.

    python -I scripts/bench-summary.py                      la dernière session
    python -I scripts/bench-summary.py A.log B.log          plusieurs, côte à côte
    python -I scripts/bench-summary.py --skip 120 A.log     sans les 120 premières secondes (menus, chargement)
    python -I scripts/bench-summary.py --window 180 A.log   les 180 s qui suivent la première image du monde
                                                            (ce que scripts\\bench-run.ps1 mesure)
    ... --label nom --csv fichier.csv                       ajoute la ligne de chaque session à un tableau

Lit les lignes « N fps, M ms/frame (P preparing: copies C ms ...; G on the GPU; B copying back ...) » que la couche
écrit toutes les 5 secondes. Seule la bibliothèque standard est utilisée.
"""
import argparse
import csv
import glob
import os
import re
import statistics
import sys

LINE = re.compile(
    r'^(\S+)Z\s+INFO victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: copies ([\d.]+) ms ([\d.]+) MB, '
    r'textures ([\d.]+) ms ([\d.]+) MB; ([\d.]+) on the GPU; ([\d.]+) copying back ([\d.]+) MB\), (\d+) draws/frame')
SETTINGS = re.compile(r'switches: (.*)$')
ANSI = re.compile(r'\x1b\[[0-9;]*m')
THREADS = ('VICTORY_WIDE_THREADS', 'VICTORY_THIN_THREADS', 'VICTORY_LAND_THREADS', 'VICTORY_DSTORAGE_WORKERS')


def seconds(stamp):
    h, m, s = stamp.split('T')[1].split(':')
    return int(h) * 3600 + int(m) * 60 + float(s)


def read(path):
    rows, switches, start = [], '', None
    with open(path, encoding='utf-8', errors='replace') as f:
        for raw in f:
            line = ANSI.sub('', raw)
            if not switches and (m := SETTINGS.search(line)):
                switches = m.group(1)
            m = LINE.match(line)
            if not m:
                continue
            t = seconds(m.group(1))
            start = t if start is None else start
            fps, ms, prep, copies, cmb, tex, tmb, gpu, back, bmb, draws = (float(x) for x in m.groups()[1:])
            rows.append(dict(t=t - start, fps=fps, ms=ms, prep=prep, copies=copies, cmb=cmb, tex=tex, gpu=gpu, back=back, bmb=bmb, draws=draws))
    return rows, switches


def worst(values, share=0.1):
    values = sorted(values)
    return statistics.mean(values[:max(1, int(len(values) * share))])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('logs', nargs='*')
    ap.add_argument('--skip', type=float, default=60, help='secondes ignorées au début (défaut 60 ; sans effet avec --window)')
    ap.add_argument('--min-draws', type=float, default=200, help='mesures gardées : celles où le monde est affiché (défaut 200 dessins par image)')
    ap.add_argument('--window', type=float, help='ne garder que ce nombre de secondes après la première image du monde')
    ap.add_argument('--label', default='')
    ap.add_argument('--csv', help='tableau auquel ajouter une ligne par session')
    a = ap.parse_args()
    logs = a.logs or sorted([f for pat in ('foxhound-*.log', 'victory-nvidia-*.log') for f in glob.glob(os.path.join(os.environ.get('LOCALAPPDATA', '.'), 'victory', 'logs', pat))], key=os.path.getmtime)[-1:]
    if not logs:
        sys.exit('aucun journal')
    cols = []
    for path in logs:
        rows, switches = read(path)
        world = next((r['t'] for r in rows if r['draws'] >= a.min_draws), None)
        if a.window is not None:
            # Toutes les mesures de la fenêtre, plans peu chargés compris : le temps passé est le même d'une session
            # à l'autre, donc la moyenne des images/s se compare (images affichées sur la fenêtre / sa durée).
            rows = [] if world is None else [r for r in rows if world <= r['t'] <= world + a.window]
        else:
            rows = [r for r in rows if r['t'] >= a.skip and r['draws'] >= a.min_draws]
        if len(rows) < 3:
            print(f'{os.path.basename(path)} : trop peu de mesures')
            continue
        med = lambda k: statistics.median(r[k] for r in rows)
        mean = lambda k: statistics.mean(r[k] for r in rows)
        name = a.label or os.path.basename(path)
        found = {k: (m.group(1) if (m := re.search(k + r'=(\S+)', switches)) else 'défaut') for k in THREADS}
        values = [
            ('mesures (5 s chacune)', f'{len(rows)}'),
            ('images/s, moyenne', f"{mean('fps'):.2f}"),
            ('images/s, médiane', f"{med('fps'):.1f}"),
            ('images/s, 10 % les pires', f"{worst([r['fps'] for r in rows]):.1f}"),
            ('ms par image, médiane', f"{med('ms'):.1f}"),
            ('  préparation (processeur)', f"{med('prep'):.1f}"),
            ('    dont copies', f"{med('copies'):.1f} ({med('cmb'):.0f} Mo)"),
            ('    dont textures', f"{med('tex'):.1f}"),
            ('  recopie vers le jeu', f"{med('back'):.1f} ({med('bmb'):.0f} Mo)"),
            ('  sur la carte graphique', f"{med('gpu'):.1f}"),
            ('dessins par image, moyenne', f"{mean('draws'):.0f}"),
            ('monde affiché après (s)', '-' if world is None else f'{world:.0f}'),
        ] + [(k, v) for k, v in found.items()]
        cols.append((name, values))
        if a.csv:
            new = not os.path.exists(a.csv)
            with open(a.csv, 'a', newline='', encoding='utf-8') as f:
                w = csv.writer(f, delimiter=';')
                if new:
                    w.writerow(['essai', 'journal', 'mesures', 'fps_moyenne', 'fps_mediane', 'fps_pires', 'ms_mediane', 'preparation', 'copies', 'recopie', 'dessins'] + list(THREADS))
                w.writerow([name, os.path.basename(path), len(rows), f"{mean('fps'):.2f}", f"{med('fps'):.1f}", f"{worst([r['fps'] for r in rows]):.1f}",
                            f"{med('ms'):.1f}", f"{med('prep'):.1f}", f"{med('copies'):.1f}", f"{med('back'):.1f}", f"{mean('draws'):.0f}"] + [found[k] for k in THREADS])
    if not cols:
        return
    width = max(len(k) for _, rows in cols for k, _ in rows) + 2
    print(''.ljust(width) + ''.join(name[:30].ljust(32) for name, _ in cols))
    for i, (k, _) in enumerate(cols[0][1]):
        print(k.ljust(width) + ''.join((rows[i][1] if i < len(rows) else '').ljust(32) for _, rows in cols))


if __name__ == '__main__':
    main()
