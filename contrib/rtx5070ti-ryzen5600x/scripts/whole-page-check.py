"""Reads the whole-page check of host-copy refreshes (VICTORY_REFRESH_SPLIT=1) from a game log.

Usage: python whole-page-check.py [game log]   (no argument: the newest log)

Every second the game logs "whole-page check of rewritten pages": of 1 page in 256 that a refresh
copies again, how many 4 KiB pieces were byte-for-byte the same as the copy's CPU side (copied for
nothing), in two groups:
  - safe: copies with no card side, or whose card side no declared shader write touches (skipping an
    equal piece there changes nothing the card sees);
  - risky: copies in the card's memory that shaders write (skipping there can leave stale data on
    the card: what broke VICTORY_SEND_CHANGED).
And how fast the CPU side and title memory read (GB/s): if the CPU side is slow to read, comparing
before copying costs more than copying. Only seconds in the world count (>= 40,000 list calls).
"""
import glob
import os
import re
import statistics as st
import sys

ANSI = re.compile(r'\x1b\[[0-9;]*m')
FR = re.compile(r'frame_times: frame times: (\d+) frames, median ([\d.]+) ms')
THIN = re.compile(r'list calls translated .*?: (\d+) in')
REFRESH = re.compile(r"host copies' refreshes, per frame .*?; ([\d.]+) MB copied of pages never taken before, ([\d.]+) MB of pages taken before and written since")
WHOLE = re.compile(
    r'whole-page check of rewritten pages .*?: (\d+) pages of copies whose card side no declared shader write touches, ([\d.]+) % of their 4 KiB pieces equal to title memory; '
    r'(\d+) pages of card copies shaders write, ([\d.]+) % equal; in the pieces that differed ([\d.]+) % of the 64-byte lines differed; '
    r'reading the CPU side ([\d.]+) GB/s, title memory ([\d.]+) GB/s \(([\d.]+) ms a frame')


def main():
    log = sys.argv[1] if len(sys.argv) > 1 else max(glob.glob(os.path.join(os.environ['LOCALAPPDATA'], 'victory', 'logs', 'victory-*.log')), key=os.path.getmtime)
    print(f'log: {log}')
    secs, cur = [], {}
    for line in open(log, encoding='utf-8', errors='replace'):
        if 'INFO' not in line:
            continue
        line = ANSI.sub('', line)
        f = FR.search(line)
        if f:
            if 'n' in cur:
                secs.append(cur)
            cur = {'n': int(f.group(1)), 'med': float(f.group(2))}
            continue
        if 'n' not in cur:
            continue
        x = THIN.search(line)
        if x:
            cur['calls'] = int(x.group(1))
        x = REFRESH.search(line)
        if x:
            cur['new_mb'], cur['re_mb'] = float(x.group(1)), float(x.group(2))
        x = WHOLE.search(line)
        if x:
            cur['w'] = [float(g) for g in x.groups()]
    if 'n' in cur:
        secs.append(cur)
    sel = [s for s in secs if s.get('calls', 0) >= 40000 and 'w' in s]
    if not sel:
        raise SystemExit('No "whole-page check" lines in seconds in the world: is VICTORY_REFRESH_SPLIT=1 set, with a build that has it?')
    n0 = sum(s['w'][0] for s in sel)
    n2 = sum(s['w'][2] for s in sel)
    eq0 = sum(s['w'][0] * s['w'][1] for s in sel) / n0 if n0 else 0.0
    eq2 = sum(s['w'][2] * s['w'][3] for s in sel) / n2 if n2 else 0.0
    lines = st.median(s['w'][4] for s in sel)
    held = st.median(s['w'][5] for s in sel if s['w'][5] > 0)
    title = st.median(s['w'][6] for s in sel if s['w'][6] > 0)
    cost = st.median(s['w'][7] for s in sel)
    re_mb = st.median(s['re_mb'] for s in sel if 're_mb' in s)
    fps = sum(s['n'] for s in sel) / len(sel)
    share0 = n0 / (n0 + n2) if n0 + n2 else 0.0
    print(f'{len(sel)} s in the world, {fps:.2f} rendered fps, median frame {st.median(s["med"] for s in sel):.1f} ms')
    print(f'whole pages compared: {n0:.0f} safe + {n2:.0f} risky ({100 * share0:.0f} % safe)')
    print(f'4 KiB pieces equal (copied for nothing): safe {eq0:.1f} %, risky {eq2:.1f} %')
    print(f'in the pieces that differed, 64-byte lines that changed: {lines:.1f} % (median)')
    print(f'reading the CPU side: {held:.2f} GB/s; title memory: {title:.2f} GB/s; the check cost {cost:.3f} ms a frame')
    skip = re_mb * share0 * eq0 / 100
    print(f'\ncopied again per frame (pages taken before and written since): {re_mb:.1f} MB (median)')
    print(f'safe upper bound of skipping equal pieces: {skip:.1f} MB a frame neither copied nor sent to the card')
    if held > 0:
        print(f'  comparing those {re_mb * share0:.1f} MB against the CPU side would cost ~{re_mb * share0 / held:.2f} ms a frame of reads alone')


if __name__ == '__main__':
    main()
