#!/usr/bin/env python3
"""Pairs each screenshot of scripts/watch-screen.ps1 with the layer's log line of
the same moment, and says how dark each picture is.

    python3 scripts/shots_vs_log.py <log file> <shots folder> [--out report.md]

A shot is named shot-<UTC yyyymmdd-HHMMSS.fff>.jpg; the log's lines carry UTC
timestamps. Each shot gets the frame-rate line that covers it (the first one
written at or after it: the line sums up the five seconds before it) and the
texture queue's room line nearest it. Darkness is measured on the scene band
(rows 8% to 78%, above the subtitles): its mean luma, and the share of pixels
under luma 16. A shot is called BLACK when that share is 0.92 or more, DARK
from 0.6. The report ends with the log's numbers averaged over black shots and
over the others, which is where a cause shows.

If the shots folder holds the watcher's memory.csv (every 5 s: the game's
private bytes and the card memory it holds), each shot also gets the row
nearest it, and the report ends with how private bytes and shared card memory
moved over the run: a leak shows as a line that only rises.
"""
import argparse
import bisect
import csv
import datetime as dt
import pathlib
import re
import sys

import numpy as np
from PIL import Image

FPS = re.compile(
    r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z  INFO victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame '
    r'\(([\d.]+) preparing: copies ([\d.]+) ms ([\d.]+) MB, textures ([\d.]+) ms ([\d.]+) MB; ([\d.]+) on the GPU; '
    r'([\d.]+) copying back[^)]*\), (\d+) draws/frame, dropped (\d+) without a host pipeline \((\d+) being made\) '
    r'and (\d+) indirect.*?textures picked by index: (\d+) uploaded so far \((\d+) MB\), (\d+) waiting'
)
ROOM = re.compile(
    r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z .*the texture queue's room: (\d+) MB in use - (\d+) MB free in texture blocks "
    r"\+ (\d+) MB kept for card copies of title buffers \+ (\d+) MB kept for render targets = (\d+) MB against a line of (\d+) MB.*?: (room|no room)"
)
SHOT = re.compile(r'shot-(\d{8}-\d{6}\.\d{3})\.(?:jpg|png)$')


def when(stamp):
    return dt.datetime.strptime(stamp[:26], '%Y-%m-%dT%H:%M:%S.%f')


def read_log(path):
    frames, rooms = [], []
    with open(path, encoding='utf-8', errors='replace') as f:
        for line in f:
            if m := FPS.match(line):
                g = m.groups()
                frames.append((when(g[0]), {
                    'fps': float(g[1]), 'ms': float(g[2]), 'prep': float(g[3]), 'gpu': float(g[8]),
                    'draws': int(g[10]), 'dropped': int(g[11]), 'indirect_dropped': int(g[13]),
                    'tex_up': int(g[14]), 'tex_mb': int(g[15]), 'tex_wait': int(g[16]),
                }))
            elif m := ROOM.match(line):
                g = m.groups()
                rooms.append((when(g[0]), {'vram_total': int(g[5]), 'vram_line': int(g[6]), 'room': g[7] == 'room'}))
    return frames, rooms


def read_memory(folder):
    path = pathlib.Path(folder) / 'memory.csv'
    if not path.exists():
        return []
    rows = []
    with open(path, encoding='ascii', errors='replace', newline='') as f:
        for r in csv.DictReader(f):
            try:
                rows.append((when(r['utc']), {k: int(v) if v.lstrip('-').isdigit() else None for k, v in r.items() if k != 'utc'}))
            except (KeyError, ValueError):
                continue
    return rows


def nearest(times, rows, t):
    if not rows:
        return None
    i = bisect.bisect_left(times, t)
    k = min(range(max(0, i - 1), min(len(rows), i + 1)), key=lambda k: abs((times[k] - t).total_seconds()))
    return rows[k][1]


def darkness(path):
    img = Image.open(path).convert('L')
    a = np.asarray(img, dtype=np.uint8)
    h = a.shape[0]
    band = a[int(h * 0.08):int(h * 0.78)]
    return {'luma': float(band.mean()), 'black_share': float((band < 16).mean()), 'whole_luma': float(a.mean())}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('log')
    ap.add_argument('shots')
    ap.add_argument('--out')
    a = ap.parse_args()
    frames, rooms = read_log(a.log)
    if not frames:
        sys.exit('no frame-rate lines in the log')
    memory = read_memory(a.shots)
    mt = [t for t, _ in memory]
    ft = [t for t, _ in frames]
    rt = [t for t, _ in rooms]
    shots = sorted(p for p in pathlib.Path(a.shots).iterdir() if SHOT.search(p.name))
    rows = []
    for p in shots:
        t = dt.datetime.strptime(SHOT.search(p.name).group(1), '%Y%m%d-%H%M%S.%f')
        i = bisect.bisect_left(ft, t)
        if i >= len(frames):
            continue
        fr = frames[i][1]
        room = None
        if rooms:
            j = min(range(max(0, bisect.bisect_left(rt, t) - 1), min(len(rooms), bisect.bisect_left(rt, t) + 1)),
                    key=lambda k: abs((rt[k] - t).total_seconds()))
            room = rooms[j][1]
        d = darkness(p)
        state = 'BLACK' if d['black_share'] >= 0.92 else 'DARK' if d['black_share'] >= 0.6 else 'ok'
        rows.append((t, p.name, state, d, fr, room, nearest(mt, memory, t)))
    out = []
    out.append(f'# {len(rows)} shots against {pathlib.Path(a.log).name}\n')
    out.append('| UTC | shot | picture | scene luma | black % | fps | draws | dropped | indirect dropped | tex waiting | tex MB | VRAM / line | room | private MB | card shared MB |')
    out.append('|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|')
    for t, name, state, d, fr, room, mem in rows:
        v = f"{room['vram_total']}/{room['vram_line']}" if room else '-'
        rm = ('yes' if room['room'] else 'NO') if room else '-'
        out.append(f"| {t:%H:%M:%S} | {name} | {state} | {d['luma']:.0f} | {100 * d['black_share']:.0f} | {fr['fps']:.1f} | "
                   f"{fr['draws']} | {fr['dropped']} | {fr['indirect_dropped']} | {fr['tex_wait']} | {fr['tex_mb']} | {v} | {rm} | "
                   f"{(mem or {}).get('private_mb', '-')} | {(mem or {}).get('gpu_shared_mb', '-')} |")
    for label, pick in (('BLACK or DARK shots', lambda s: s != 'ok'), ('ok shots', lambda s: s == 'ok')):
        sel = [r for r in rows if pick(r[2]) and r[4]['draws'] >= 500]
        if not sel:
            continue
        mean = lambda k: sum(r[4][k] for r in sel) / len(sel)
        out.append(f"\n**{label}** (in the world, {len(sel)}): fps {mean('fps'):.1f}, dropped {mean('dropped'):.0f}, "
                   f"indirect dropped {mean('indirect_dropped'):.0f}, textures waiting {mean('tex_wait'):.0f}, "
                   f"textures up {mean('tex_mb'):.0f} MB")
    if memory:
        out.append('\n**Memory over the run** (memory.csv, by minute from its first row):\n')
        out.append('| minute | private MB | working set MB | card dedicated MB | card shared MB | PC free MB |')
        out.append('|---|---|---|---|---|---|')
        start, seen = memory[0][0], set()
        for t, m in memory:
            minute = int((t - start).total_seconds() // 60)
            if minute in seen:
                continue
            seen.add(minute)
            out.append(f"| {minute} | {m.get('private_mb')} | {m.get('working_set_mb')} | {m.get('gpu_dedicated_mb')} | "
                       f"{m.get('gpu_shared_mb')} | {m.get('pc_available_mb')} |")
    text = '\n'.join(out) + '\n'
    if a.out:
        pathlib.Path(a.out).write_text(text, encoding='utf-8')
    print(text)


if __name__ == '__main__':
    main()
