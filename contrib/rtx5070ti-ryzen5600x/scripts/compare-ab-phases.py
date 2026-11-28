"""Summarize completed native-frame A/B phases in one diagnostics run."""
import argparse
import json
import re
import statistics as st
from datetime import datetime
from pathlib import Path

def stamp(s):
    return datetime.fromisoformat(s.replace('Z', '+00:00')).timestamp()

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('log', type=Path)
parser.add_argument('--start', required=True, help='UTC time after the world was visibly loaded')
parser.add_argument('--out', type=Path)
args = parser.parse_args()
rows, phases, current = [], [], None
patterns = {
    'calls': r'list calls translated .*?: (\d+) in',
    'read_wait_ms': r'by what settled:.*title memory read ([\d.]+),',
    'refused': r'steps done on the card.*?; ([\d.]+) submissions refused',
    'copies': r'constants captured after placed copies.*?: ([\d.]+) copies',
    'capture_ms': r'constants captured after placed copies.*? ([\d.]+) ms making',
    'lane_ms': r'submissions prepared by a thread of ours.*?that thread worked ([\d.]+) ms',
}
for line in args.log.read_text(encoding='utf-8-sig', errors='replace').splitlines():
    line = re.sub(r'\x1b\[[0-9;]*m', '', line)
    m = re.match(r'^(\d{4}-\d\d-\d\dT\S+Z) ', line)
    if not m:
        continue
    t = stamp(m[1])
    m = re.search(r'A/B phase (\d+) bits (\d+) on \[.*?\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+)', line)
    if m:
        phases.append({'end': t, 'phase': int(m[1]), 'on': int(m[2]) & 1,
                       'raw_frames': int(m[3]), 'raw_mean_ms': float(m[4]),
                       'raw_median_ms': float(m[5]), 'raw_p90_ms': float(m[6])})
    m = re.search(r'frame_times: frame times: (\d+) frames, median ([\d.]+) ms', line)
    if m:
        if current:
            rows.append(current)
        current = {'t': t, 'frames': int(m[1]), 'frame_ms': float(m[2]), 'copies': 0.0, 'capture_ms': 0.0}
    if current:
        for key, regex in patterns.items():
            m = re.search(regex, line)
            if m:
                current[key] = float(m[1])
if current:
    rows.append(current)

fields = ['frame_ms', 'calls', 'read_wait_ms', 'refused', 'copies', 'capture_ms', 'lane_ms']
def med(rs, key):
    values = [r[key] for r in rs if key in r]
    return round(st.median(values), 3) if values else None

accepted = []
phase_summaries = []
previous = None
start = stamp(args.start)
for phase in phases:
    if previous is not None:
        selected = [r for r in rows if max(previous + 8, start) <= r['t'] <= phase['end'] - 2 and r.get('calls', 0) >= 20000]
        if len(selected) >= 10:
            for r in selected:
                r['on'] = phase['on']
                r['phase'] = phase['phase']
            accepted.extend(selected)
            phase_summaries.append({'phase': phase['phase'], 'on': phase['on'], 'seconds': len(selected),
                                    'native_frames': sum(r['frames'] for r in selected),
                                    **{key: med(selected, key) for key in fields}})
    previous = phase['end']
summary = {'log': str(args.log), 'start_utc': args.start,
           'note': 'medians of per-second native frame samples; first 8 and last 2 seconds of each phase excluded; completed phases only',
           'phases': phase_summaries, 'groups': []}
for on in (0, 1):
    rs = [r for r in accepted if r['on'] == on]
    summary['groups'].append({'on': on, 'seconds': len(rs), 'native_frames': sum(r['frames'] for r in rs),
                              **{key: med(rs, key) for key in fields}})
off, on = summary['groups']
if off['frame_ms'] and on['frame_ms']:
    summary['fps_ratio_pct'] = round((off['frame_ms'] / on['frame_ms'] - 1) * 100, 2)
    summary['frame_ms_saved'] = round(off['frame_ms'] - on['frame_ms'], 3)
print(json.dumps(summary, indent=2))
if args.out:
    args.out.write_text(json.dumps(summary, indent=2), encoding='utf-8')
