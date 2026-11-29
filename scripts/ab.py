"""Reads the VICTORY_AB phase lines of a log and compares the switch combinations at an equal number of draws.
Usage: python -I ab.py <log path> [draws to compare at, default 6000]
Each combination gets its own level, all share one slope (ms per draw), fitted by least squares;
the first phases (loading, under 3000 draws) are left out."""
import re, sys
from collections import defaultdict

path, at = sys.argv[1], float(sys.argv[2]) if len(sys.argv) > 2 else 6000.0
rx = re.compile(r"A/B phase (\d+) bits (\d+) on \[([^\]]*)\]: (\d+) frames, mean ([\d.]+) ms, median ([\d.]+), p90 ([\d.]+), (\d+) draws")
rows = []
for line in open(path, encoding="utf-8", errors="replace"):
    m = rx.search(line)
    if m and int(m.group(8)) > 3000:
        rows.append((int(m.group(2)), m.group(3), float(m.group(5)), float(m.group(7)), float(m.group(8))))
if not rows:
    sys.exit("no A/B phases with draws")
arms = defaultdict(list)
for bits, names, mean, p90, draws in rows:
    arms[(bits, names)].append((mean, p90, draws))
# Pooled slope: sum over arms of covariance / variance of draws around each arm's own means.
num = den = 0.0
for v in arms.values():
    md = sum(d for _, _, d in v) / len(v)
    mm = sum(m for m, _, _ in v) / len(v)
    num += sum((d - md) * (m - mm) for m, _, d in v)
    den += sum((d - md) ** 2 for _, _, d in v)
slope = num / den if den else 0.0
print(f"{len(rows)} phases, slope {slope * 1000:.2f} ms per 1000 draws, compared at {at:.0f} draws")
for (bits, names), v in sorted(arms.items()):
    adj = [m - slope * (d - at) for m, _, d in v]
    p90 = [p - slope * (d - at) for _, p, d in v]
    mean = sum(adj) / len(adj)
    spread = (max(adj) - min(adj)) / 2 if len(adj) > 1 else 0.0
    print(f"  bits {bits} [{names or '-'}]: n={len(v)}  {mean:6.1f} ms ±{spread:4.1f}  (p90 {sum(p90) / len(p90):6.1f}, draws {sum(d for *_, d in v) / len(v):6.0f})")
