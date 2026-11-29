"""Sums up each scripted move of a VICTORY_TELEPORT session.

    python -I scripts/teleport-report.py <victory log> [<memlog.tsv> <job name>]

Per move: where the player landed (and whether it held), the streaming reads
before and after, the longest frame after it (with its VICTORY_LONG_FRAME
breakdown), how many frames were long, the time to settle (the last long
frame before the next move or 60 s), and with the memlog the private GB and
page reads per second in that time.

Each move is classed: `held` (the player stayed at the target), `put back`
(the title took the player back during or right after the hold), `relocated`
(held, then the title moved the player more than 8 m at once: a respawn after a
death; the ped lying lower than where it stood came before those seen),
`walked off` (more than 5 m off at the end, no jump). A summary table ends it.
"""
import re
import sys
from datetime import datetime, timedelta, timezone

ANSI = re.compile(r"\x1b\[[0-9;]*m")
TIME = re.compile(r"^(\d{4}-\d\d-\d\dT[\d:.]+)Z\s")


def when(line):
    m = TIME.match(line)
    return datetime.fromisoformat(m.group(1)).replace(tzinfo=timezone.utc) if m else None


def field(line, name):
    m = re.search(name + r"=(Some\(\[[^\]]*\]\)|\[[^\]]*\]|\"[^\"]*\"|\S+)", line)
    return m.group(1) if m else None


def vec(text):
    m = re.search(r"\[([^\]]*)\]", text or "")
    return [float(v) for v in m.group(1).split(",")] if m else None


def main():
    log = sys.argv[1]
    moves, probes, longs = [], [], []
    for raw in open(log, encoding="utf-8", errors="replace"):
        line = ANSI.sub("", raw)
        t = when(line)
        if t is None:
            continue
        if "teleport: moving the player" in line:
            moves.append({"t": t, "label": field(line, "label"), "to": vec(field(line, "to")), "dist": field(line, "distance"),
                          "guard": field(line, "guard"), "stale": field(line, "stale"), "after": [], "jumps": [], "dropped": 0, "last": 0.0})
        elif "teleport: held (" in line and moves:
            moves[-1]["dropped"] = int(field(line, "dropped") or 0)
            moves[-1]["last"] = float(field(line, "in_the_last_half_second") or 0)
        elif "teleport: after the hold" in line and moves:
            moves[-1]["after"].append((field(line, "stuck"), vec(field(line, "position"))))
        elif "teleport: the title moved the player" in line and moves:
            moves[-1]["jumps"].append((t, vec(field(line, "to")), field(line, "after_our_move_s")))
        elif "teleport probe: the player is at" in line:
            probes.append((t, vec(field(line, "position")), int(field(line, "stream_reads_5s") or 0), int(field(line, "stream_mb_5s") or 0)))
        elif "longframe: long frame:" in line:
            ms = float(re.search(r"long frame: ([\d.]+) ms", line).group(1))
            longs.append((t, ms, line.split("long frame:", 1)[1].strip()))
    mem = []
    if len(sys.argv) > 3:
        day = moves[0]["t"].astimezone().date() if moves else None
        for row in open(sys.argv[2], encoding="utf-8", errors="replace"):
            cols = row.rstrip("\n").split("\t")
            if len(cols) < 7 or cols[1] != sys.argv[3]:
                continue
            try:
                local = datetime.combine(day, datetime.strptime(cols[0], "%I:%M:%S %p").time()).astimezone()
                mem.append((local, float(cols[3]), float(cols[5].replace(",", ""))))
            except ValueError:
                pass
    if not moves:
        print("no moves in", log)
        return
    for i, m in enumerate(moves):
        start = m["t"]
        end = moves[i + 1]["t"] if i + 1 < len(moves) else start + timedelta(seconds=60)
        end = min(end, start + timedelta(seconds=60))
        window = [l for l in longs if start <= l[0] < end]
        worst = max(window, key=lambda l: l[1], default=None)
        settle = (window[-1][0] - start).total_seconds() if window else 0.0
        before = [p for p in probes if start - timedelta(seconds=6) <= p[0] < start]
        after = [p for p in probes if start <= p[0] < end]
        zs = [p[1][2] for p in after if p[1]]
        landed = m["after"][-1][1] if m["after"] else None
        # Held: the player stayed where it was put (across; it may fall to the ground below).
        held = (landed, landed is not None and m["to"] is not None and ((landed[0] - m["to"][0]) ** 2 + (landed[1] - m["to"][1]) ** 2) ** 0.5 < 5)
        first = m["after"][0][1] if m["after"] else None
        def across(a, b):
            return ((a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2) ** 0.5 if a and b else float("inf")
        jumps = [j for j in m["jumps"] if j[0] < end]
        if not jumps:  # logs before the jump line: a jump between the looks after the hold
            pos = [a[1] for a in m["after"] if a[1]]
            jumps = [(None, b, "?") for a, b in zip(pos, pos[1:]) if across(a, b) > 12][:1]
        if across(first, m["to"]) > 5 or m["last"] > 20:
            cls = "put back"
        elif jumps:
            cls = f"relocated after {jumps[0][2]} s to {[round(v, 1) for v in jumps[0][1]]}"
        elif not held[1]:
            cls = "walked off"
        else:
            cls = "held"
        afterz = [a[1][2] for a in m["after"] if a[1]]
        m["class"], m["n_long"], m["worst"] = cls, len(window), worst[1] if worst else 0.0
        print(f"== {m['label']} at {start.astimezone():%H:%M:%S}, {m['dist']} m to {m['to']} (guard {m['guard']}, stale {m['stale']}, dropped {m['dropped']})")
        print(f"   {cls.upper()}: landed {held[0]}  z in the 15 s after the hold: {[round(z, 2) for z in afterz]}  probes z: {min(zs, default=float('nan')):.1f}..{max(zs, default=float('nan')):.1f}")
        print(f"   stream reads per 5 s: before {before[-1][2] if before else '?'}, after {[p[2] for p in after[:4]]}")
        print(f"   long frames (> VICTORY_LONG_FRAME) in {(end - start).total_seconds():.0f} s: {len(window)}, settled after {settle:.1f} s")
        if worst:
            print(f"   longest {worst[1]:.0f} ms at +{(worst[0] - start).total_seconds():.1f} s: {worst[2][:300]}")
        rows = [r for r in mem if start - timedelta(seconds=10) <= r[0] < end]
        if rows:
            print(f"   memlog: private {min(r[1] for r in rows):.1f}..{max(r[1] for r in rows):.1f} GB, page reads/s max {max(r[2] for r in rows):.0f}, sum {sum(r[2] for r in rows) * 10:.0f} (10 s rows)")
    print()
    print(f"{'move':<44} {'guard':<6} {'long':>5} {'worst ms':>9}  class")
    for m in moves:
        print(f"{m['label'][:44]:<44} {str(m['guard']):<6} {m['n_long']:>5} {m['worst']:>9.0f}  {m['class']}")
    held = sum(1 for m in moves if m["class"] == "held")
    print(f"held {held} of {len(moves)}")


if __name__ == "__main__":
    main()
