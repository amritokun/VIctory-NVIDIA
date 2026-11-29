"""Sums up play logs (`victory-nvidia-play-*.log`) side by side, so that two
runs of the same route can be compared: how the run ended, frame rate in the
world, where the submitting thread's time goes, card memory, textures waiting.

    python -I scripts/bench.py <log> [<log> ...]
    python -I scripts/bench.py --last 2          # the newest logs in %LOCALAPPDATA%\\victory\\logs
    python -I scripts/bench.py --self-test

Frame rate counts the 5 s lines of `victory_gpu::host` with WORLD draws a
frame or more (menus and loading screens draw far fewer), as docs of #196 do.
Those lines are averages over 5 s: the table has no per-frame p95/p99.
Only the standard library is used.
"""

import argparse
import gzip
import os
import re
import statistics
import sys

WORLD = 2000

TIME = re.compile(r"^(\d{4}-\d\d-\d\dT(\d\d):(\d\d):(\d\d(?:\.\d+)?))Z")
FPS = re.compile(
    r"INFO victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: copies ([\d.]+) ms"
    r".*?; ([\d.]+) on the GPU.*? (\d+) draws/frame, dropped (\d+) (?:without a host pipeline|draws or dispatches)"
)
SUBMIT = re.compile(
    r"preparing per frame, the submitting thread: ([\d.]+) ms in its submissions"
    r".*? ([\d.]+) in the lists' steps \(refreshes ([\d.]+) in"
)
ROOM = re.compile(
    r"the texture queue's room: (\d+) MB in use - (\d+) MB free in texture blocks.*?"
    r"(\d+) MB kept for render targets = \d+ MB against a line of (\d+) MB \([\d.]+ % of a budget of (\d+) MB[^)]*\): (.*)$"
)
QUEUE = re.compile(r"textures picked by index, the queue: \d+ slots, (\d+) of them due")
FRAMEGEN = re.compile(r"DLSS Frame Generation: (\d+) presents with it on, \d+ off, (\d+) frames shown")
DLSS = re.compile(r"[\d.]+ upscalings by DLSS, ([\d.]+) failed")
COMMITTED = re.compile(r"memory now: committed (\d+) MB")
CONSOLE = re.compile(r"console=(\S+)")
SWITCH = re.compile(r"\b(VICTORY_[A-Z0-9_]+)=('[^']*'|\S+)")


def seconds(line):
    m = TIME.match(line)
    return int(m[2]) * 3600 + int(m[3]) * 60 + float(m[4]) if m else None


def read(lines):
    """What one log says, as plain numbers (see `rows` for their names)."""
    r = {"fps": [], "frame": [], "copies": [], "gpu": [], "dropped": [], "submit": [], "steps": [],
         "refresh": [], "use": [], "holes": [], "targets": [], "line": [], "budget": [], "full": 0,
         "rooms": 0, "committed": [], "due": [], "fg_on": [], "fg_shown": [], "dlss_fail": 0, "dlss": 0,
         "errors": 0, "stale": 0, "vram_out": 0, "first_vram_out": None, "end": "cut off", "start": None,
         "last": None, "console": "?", "switches": {}}
    for line in lines:
        t = seconds(line)
        if t is not None and r["start"] is not None and t < r["start"] - 43200:
            t += 86400  # the run went past midnight
        if t is not None:
            r["start"] = t if r["start"] is None else r["start"]
            r["last"] = t
        elif line.startswith("# console="):
            r["console"] = CONSOLE.search(line)[1]
            r["switches"] = dict(SWITCH.findall(line))
            continue
        if " ERROR " in line:
            r["errors"] += 1
        if "is stale after its refresh" in line:
            r["stale"] += 1
        if "out of VRAM" in line:
            r["vram_out"] += 1
            if r["first_vram_out"] is None and t is not None:
                r["first_vram_out"] = t
        if m := FPS.search(line):
            if int(m[6]) >= WORLD:
                r["fps"].append(float(m[1]))
                r["frame"].append(float(m[2]))
                r["copies"].append(float(m[4]))
                r["gpu"].append(float(m[5]))
                r["dropped"].append(int(m[7]))
        elif m := SUBMIT.search(line):
            r["submit"].append(float(m[1]))
            r["steps"].append(float(m[2]))
            r["refresh"].append(float(m[3]))
        elif m := ROOM.search(line):
            r["use"].append(int(m[1]))
            r["holes"].append(int(m[2]))
            r["targets"].append(int(m[3]))
            r["line"].append(int(m[4]))
            r["budget"].append(int(m[5]))
            r["rooms"] += 1
            r["full"] += m[6].startswith("no room")
        elif m := COMMITTED.search(line):
            r["committed"].append(int(m[1]))
        elif m := QUEUE.search(line):
            r["due"].append(int(m[1]))
        elif m := FRAMEGEN.search(line):
            r["fg_on"].append(int(m[1]))
            r["fg_shown"].append(int(m[2]))
        elif m := DLSS.search(line):
            r["dlss"] += 1
            r["dlss_fail"] += float(m[1]) > 0
        if "host GPU failure" in line or "a host command list did not close" in line:
            r["end"] = "CRASH"
        elif "settings menu: restarting" in line and r["end"] != "CRASH":
            r["end"] = "warm-up restart"
        elif "ending the title" in line and r["end"] != "CRASH":
            r["end"] = "closed"
    return r


def pct(values, p):
    if not values:
        return None
    s = sorted(values)
    return s[min(len(s) - 1, int(p * len(s)))]


def mean(values):
    return statistics.fmean(values) if values else None


def num(v, digits=1):
    return "-" if v is None else f"{v:.{digits}f}" if isinstance(v, float) else str(v)


def clock(t):
    return "-" if t is None else f"{int(t // 60)}:{int(t % 60):02d}"


def rows(r):
    """The table's rows for one run: (name, text)."""
    length = None if r["start"] is None else r["last"] - r["start"]
    first = None if r["first_vram_out"] is None else r["first_vram_out"] - r["start"]
    return [
        ("console", r["console"]),
        ("length (min:s)", clock(length)),
        ("end", r["end"]),
        ("ERROR lines", r["errors"]),
        ("stale copies (VICTORY_REFRESH_CHECK)", r["stale"]),
        ("out of VRAM (first at)", f"{r['vram_out']} ({clock(first)})"),
        ("DLSS failing lines", f"{r['dlss_fail']} / {r['dlss']}"),
        (f"world 5 s lines (>= {WORLD} draws)", len(r["fps"])),
        ("fps p10 / median / p90", " / ".join(num(pct(r["fps"], p)) for p in (0.1, 0.5, 0.9))),
        ("ms/frame mean", num(mean(r["frame"]), 0)),
        ("  copies ms (world)", num(mean(r["copies"]))),
        ("  on the GPU ms (world)", num(mean(r["gpu"]))),
        ("draws dropped, no pipeline (world)", num(mean(r["dropped"]), 0)),
        ("submit thread ms/frame", num(mean(r["submit"]))),
        ("  list steps ms", num(mean(r["steps"]))),
        ("  refreshes ms", num(mean(r["refresh"]))),
        ("card memory in use MB mean / max", f"{num(mean(r['use']), 0)} / {num(max(r['use'], default=None))}"),
        ("  budget MB mean / queue line MB mean", f"{num(mean(r['budget']), 0)} / {num(mean(r['line']), 0)}"),
        ("  free in texture blocks MB mean", num(mean(r["holes"]), 0)),
        ("  kept for render targets MB mean", num(mean(r["targets"]), 0)),
        ("committed MB max ('memory now' lines)", num(max(r["committed"], default=None))),
        ("texture queue full (no room)", f"{r['full']} / {r['rooms']}"),
        ("textures due mean / max", f"{num(mean(r['due']), 0)} / {num(max(r['due'], default=None))}"),
        ("frame gen: presents on / frames shown per s", f"{num(mean(r['fg_on']))} / {num(mean(r['fg_shown']))}"),
    ]


def table(names, runs):
    out = ["| | " + " | ".join(names) + " |", "|---|" + "---|" * len(names)]
    per_run = [rows(r) for r in runs]
    for i, (name, _) in enumerate(per_run[0]):
        out.append(f"| {name} | " + " | ".join(str(p[i][1]) for p in per_run) + " |")
    # The switches that differ between the runs, so that the table says what was compared.
    keys = sorted({k for r in runs for k in r["switches"]})
    for k in keys:
        values = [r["switches"].get(k, "-") for r in runs]
        if len(set(values)) > 1:
            out.append(f"| {k} | " + " | ".join(values) + " |")
    return "\n".join(out)


def self_test():
    lines = [
        "# console=series-s build=release switches: VICTORY_TEXTURE_POOL=0 VICTORY_MENU_ARGS=play 'x y.exe' --series-s",
        "2026-11-28T02:10:00.0Z  INFO start",
        "2026-11-28T02:10:05.0Z  INFO victory_gpu::host: 20.0 fps, 50.0 ms/frame (30.0 preparing: copies 12.5 ms 32.3 MB, "
        "textures 0.7 ms 14.5 MB; 3.3 on the GPU; 8.3 copying back 0.9 MB), 3033 draws/frame, dropped 359 without a host pipeline",
        "2026-11-28T02:10:06.0Z  INFO victory_gpu::host: 300.0 fps, 3.0 ms/frame (1.0 preparing: copies 0.1 ms 1 MB, "
        "textures 0.0 ms 0 MB; 0.0 on the GPU; 0.0 copying back 0 MB), 6 draws/frame, dropped 0 without a host pipeline",
        "2026-11-28T02:10:07.0Z  INFO victory_gpu::host: preparing per frame, the submitting thread: 40.0 ms in its submissions: "
        "1.0 asking, 25.0 in the lists' steps (refreshes 10.0 in 3 flushes of 3",
        "2026-11-28T02:10:08.0Z  INFO victory_gpu::host: the texture queue's room: 5676 MB in use - 0 MB free in texture blocks "
        "+ 103 MB kept for card copies of title buffers + 1781 MB kept for render targets = 7560 MB against a line of "
        "5140 MB (80.0 % of a budget of 6425 MB): no room, new textures wait",
        "2026-11-28T02:10:09.0Z  WARN victory_gpu::streamline: DLSS: slEvaluateFeature: warning: out of VRAM (39)",
        "2026-11-28T02:10:10.0Z  WARN victory_gpu::shadow: a host copy of title memory is stale after its refresh, three times",
        "2026-11-28T02:12:10.0Z ERROR victory_gpu::host: a host command list did not close (0x8007000E)",
    ]
    r = read(lines)
    assert r["console"] == "series-s" and r["switches"]["VICTORY_TEXTURE_POOL"] == "0", r["switches"]
    assert r["fps"] == [20.0] and r["copies"] == [12.5] and r["dropped"] == [359], "menu line must be left out"
    assert r["submit"] == [40.0] and r["steps"] == [25.0] and r["refresh"] == [10.0]
    assert r["use"] == [5676] and r["full"] == 1 and r["targets"] == [1781] and r["budget"] == [6425]
    assert r["vram_out"] == 1 and r["first_vram_out"] - r["start"] == 9.0
    assert r["end"] == "CRASH" and r["errors"] == 1 and r["stale"] == 1
    assert clock(r["last"] - r["start"]) == "2:10"
    assert "| end | CRASH |" in table(["a"], [r])
    # v2026.11.29.01: "dropped N draws or dispatches", and the room's budget gains "; ... after face headroom".
    new = read([
        "2026-11-29T12:07:20.8Z  INFO victory_gpu::host: 8.0 fps, 125.2 ms/frame (96.9 preparing: copies 66.4 ms 74.0 MB, "
        "textures 7.9 ms 188.7 MB; 3.7 on the GPU; 13.4 copying back 0.8 MB), 2787 draws/frame, dropped 507 draws or "
        "dispatches (0 being made) and 651 indirect",
        "2026-11-29T12:11:42.7Z  INFO victory_gpu::host: the texture queue's room: 5364 MB in use - 0 MB free in texture "
        "blocks + 121 MB kept for card copies of title buffers + 462 MB kept for render targets = 5947 MB against a line of "
        "5706 MB (88.1 % of a budget of 6474 MB; 5450 MB after face headroom, 2002 MB in texture copies): no room, new textures wait",
        "2026-11-29T12:11:43.3Z  INFO victory_gpu::host: memory now: committed 5932 MB, the card's own 606 MB in use of a budget of 7127 MB",
    ])
    assert new["fps"] == [8.0] and new["copies"] == [66.4] and new["dropped"] == [507], new["fps"]
    assert new["use"] == [5364] and new["line"] == [5706] and new["budget"] == [6474] and new["full"] == 1
    assert new["committed"] == [5932]
    late = read(["2026-11-28T23:59:00.0Z  INFO a", "2026-11-29T00:01:30.0Z  INFO b"])
    assert clock(late["last"] - late["start"]) == "2:30", "past midnight"
    print("self-test passed")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("logs", nargs="*")
    ap.add_argument("--last", type=int, help="the N newest play logs")
    ap.add_argument("--self-test", action="store_true")
    a = ap.parse_args()
    if a.self_test:
        return self_test()
    logs = list(a.logs)
    if a.last:
        folder = os.path.join(os.environ.get("LOCALAPPDATA", ""), "victory", "logs")
        found = [os.path.join(folder, f) for f in os.listdir(folder) if f.startswith("victory-nvidia-play-")]
        logs += sorted(found, key=os.path.getmtime)[-a.last:]
    if not logs:
        ap.error("no log given")
    runs = []
    for path in logs:
        with (gzip.open if path.endswith(".gz") else open)(path, "rt", encoding="utf-8", errors="replace") as f:
            runs.append(read(f))
    names = [os.path.basename(p).removeprefix("victory-nvidia-play-").removesuffix(".gz").removesuffix(".log") for p in logs]
    print(table(names, runs))


if __name__ == "__main__":
    sys.exit(main())
