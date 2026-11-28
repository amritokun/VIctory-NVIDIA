"""Compares the stretches of one play session by the F1 test switches.

Usage: python compare-switches.py [game log]   (no argument: the newest log)

Switches: HELPER THREADS (VICTORY_WIDE_THREADS), GUARDS LOCK SPIN (VICTORY_GUARDS_SPIN_US) and
SKIP SAME PAGES (VICTORY_PAGE_SKIP). The game logs each one's value at the start and at every
change ("live switch: ...", "page hash skip: ..."). Each stretch between two changes is one setting
(the three together). Left out: the 5 s after each change and the seconds with fewer than 40,000
list calls (F1 menu open, loading).

Prints each stretch, then each setting by scene weight (list calls per frame): compare only rows of
the same weight. Columns: rendered fps, median frame time, the submitting thread's work per frame
(lane), host-copy refreshes, copies in the card's memory, its wait at the kept threads' join.
"""
import glob
import os
import re
import statistics as st
import sys
from datetime import datetime

ANSI = re.compile(r'\x1b\[[0-9;]*m')
STAMP = re.compile(r'^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?)Z')
SWITCH = re.compile(r'live switch: (VICTORY_WIDE_THREADS|VICTORY_GUARDS_SPIN_US) = (\d+)')
SKIP = re.compile(r'page hash skip: (off|on) \(VICTORY_PAGE_SKIP\)')
FR = re.compile(r'frame_times: frame times: (\d+) frames, median ([\d.]+) ms')
VALS = {
    'calls': re.compile(r'list calls translated .*?: (\d+) in'),
    'lane': re.compile(r'submissions prepared by a thread of ours, per frame .*?that thread worked ([\d.]+) ms'),
    'refr': re.compile(r"in the lists' steps \(refreshes ([\d.]+) in"),
    'card': re.compile(r"([\d.]+) for copies in the card's memory, "),
    'flights': re.compile(r'([\d.]+) waiting for flights, '),
    'join': re.compile(r'fork-joins on the kept threads, per frame .*?this thread worked ([\d.]+) ms before the join and waited ([\d.]+) ms'),
}


def ts(s):
    return datetime.fromisoformat(re.sub(r'(\.\d{6})\d*', r'\1', s))


def med(sel, k):
    v = [s[k] for s in sel if k in s]
    return st.median(v) if v else float('nan')


def name(state):
    h, g, p = state
    return f"helpers {h if h else '?'} | spin {g if g is not None else '?'}us | skip {'ON' if p else 'off'}"


def main():
    log = sys.argv[1] if len(sys.argv) > 1 else max(glob.glob(os.path.join(os.environ['LOCALAPPDATA'], 'victory', 'logs', 'victory-*.log')), key=os.path.getmtime)
    print(f'log: {log}')
    state = [None, None, False]
    events, secs, cur = [], [], {}
    for line in open(log, encoding='utf-8', errors='replace'):
        if 'INFO' not in line:
            continue
        line = ANSI.sub('', line)
        m = STAMP.match(line)
        if not m:
            continue
        t = ts(m.group(1))
        g = SWITCH.search(line)
        k = SKIP.search(line)
        if g or k:
            if g:
                state[0 if g.group(1) == 'VICTORY_WIDE_THREADS' else 1] = int(g.group(2))
            else:
                state[2] = k.group(1) == 'on'
            events.append((t, tuple(state)))
            continue
        f = FR.search(line)
        if f:
            if 'n' in cur:
                secs.append(cur)
            cur = {'t': t, 'n': int(f.group(1)), 'med': float(f.group(2))}
            continue
        if 'n' not in cur:
            continue
        for key, rx in VALS.items():
            x = rx.search(line)
            if x:
                cur[key] = float(x.group(1))
                if key == 'join':
                    cur['joinwait'] = float(x.group(2))
    if cur:
        secs.append(cur)
    if not events:
        raise SystemExit('No switch values in this log: is it a build with the F1 test switches?')
    # Stretches: from each change to the next; changes under 1 s apart are one (the start logs three
    # lines, and the menu cycles through values).
    marks = []
    for t, s in events:
        if marks and (t - marks[-1][0]).total_seconds() < 1:
            marks[-1] = (marks[-1][0], s)
        else:
            marks.append((t, s))
    rows = []
    for i, (t, s) in enumerate(marks):
        end = marks[i + 1][0] if i + 1 < len(marks) else secs[-1]['t']
        sel = [x for x in secs if (x['t'] - t).total_seconds() >= 5 and x['t'] <= end and x['n'] >= 3 and x.get('calls', 0) >= 40000]
        for x in sel:
            x['state'] = s
        rows.append((t, s, sel))
    print(f"\n{'from':>8}  {'setting':<36}{'s':>5}{'fps':>7}{'frame':>8}{'lane':>7}{'refr':>7}{'card':>7}{'join':>7}{'calls':>9}")
    for t, s, sel in rows:
        if len(sel) < 3:
            continue
        fps = sum(x['n'] for x in sel) / len(sel)
        print(f"{t.strftime('%H:%M:%S'):>8}  {name(s):<36}{len(sel):>5}{fps:>7.2f}{med(sel, 'med'):>8.1f}{med(sel, 'lane'):>7.1f}{med(sel, 'refr'):>7.1f}"
              f"{med(sel, 'card'):>7.1f}{med(sel, 'joinwait'):>7.2f}{med(sel, 'calls') / 1000:>8.1f}k")
    allsel = [x for _, _, sel in rows for x in sel]
    bins = {}
    for x in allsel:
        bins.setdefault(int(x['calls'] // 10000) * 10, {}).setdefault(x['state'], []).append(x)
    print('\nBy scene weight (compare within a band; fps = rendered frames per second):')
    for b in sorted(bins):
        groups = {s: sel for s, sel in bins[b].items() if len(sel) >= 5}
        if not groups:
            continue
        print(f'--- {b}k-{b + 10}k calls per frame')
        base = None
        for s in sorted(groups, key=lambda s: (s[0] or 0, s[1] or 0, s[2])):
            sel = groups[s]
            fps = sum(x['n'] for x in sel) / len(sel)
            base = base or fps
            print(f"  {name(s):<36}{len(sel):>4} s  fps {fps:5.2f} ({100 * (fps / base - 1):+5.1f}%)  lane {med(sel, 'lane'):5.1f}"
                  f"  refr {med(sel, 'refr'):5.1f}  waiting for flights {med(sel, 'flights'):5.1f}")


if __name__ == '__main__':
    main()
