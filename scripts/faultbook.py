"""Reads the books of write faults a diagnostics run writes
(`VICTORY_FAULT_BOOK=<file>`, `crates/victory-gpu/src/faultbook.rs`): what the
title's faults on guarded view memory cost, per frame, and which blocks fault
again and again.

    python -I scripts/faultbook.py <file>.0.bin [<file>.1.bin ...] [--freq HZ]

Records of 40 bytes: ticks of the performance counter, three words, the
thread, what. The counter runs at 10 MHz on the Windows versions we run on;
`--freq` says otherwise. Only the standard library is used.
"""

import argparse
from pathlib import Path
from runpy import run_path
import bisect
import collections
import struct
import sys

message = run_path(str(Path(__file__).with_name("victory_i18n.py")))["message"]

RECORD = struct.Struct("<qQQQII")
WHAT = {
    0: "frame",
    1: "fault",
    2: "taken",
    3: "known",
    4: "asked",
    5: "ours",
    6: "alias",
    7: "open",
    9: "site",
    10: "stored",
    11: "unlocked",
}


def records(path):
    with open(path, "rb") as stream:
        data = stream.read()
    usable = len(data) - len(data) % RECORD.size
    return [RECORD.unpack_from(data, at) for at in range(0, usable, RECORD.size)]


def spread(values):
    """p50, p90, p99, max and sum of `values`."""
    if not values:
        return message("faultbook-none")
    v = sorted(values)

    def q(p):
        return v[min(len(v) - 1, int(p * len(v)))]

    return message("faultbook-spread", count=len(v), p50=f"{q(0.5):.1f}", p90=f"{q(0.9):.1f}", p99=f"{q(0.99):.1f}", max=f"{v[-1]:.1f}", total=f"{sum(v) / 1000:.2f}")


def book(path, freq):
    rs = records(path)
    print(message("faultbook-records", path=path, count=len(rs)))
    if not rs:
        return
    us = lambda ticks: ticks * 1e6 / freq
    frames = [r for r in rs if r[5] == 0]
    if frames:
        # An event at the last marker belongs to the next frame (bisect_right).
        end = frames[-1][0]
        rs = [r for r in rs if r[5] == 0 or r[0] < end]
    # The writer emits one end marker per recorded frame. Only elapsed time
    # between the first and last marker spans one fewer frame.
    n_frames = max(1, len(frames))
    if len(frames) >= 2:
        span = us(frames[-1][0] - frames[0][0]) / 1000
        print(message("faultbook-frames", count=len(frames), span=f"{span:.1f}", average=f"{span / (len(frames) - 1):.1f}"))
    counts = collections.Counter(WHAT.get(r[5], str(r[5])) for r in rs)
    print(message("faultbook-line-per-frame") + " " + ", ".join("%s %.1f" % (k, v / n_frames) for k, v in counts.most_common()))

    # Faults opened under the lock: b = blocks opened << 32 | ns waiting; c = ns holding.
    locked = [r for r in rs if r[5] == 1]
    waits = [(r[2] & 0xFFFFFFFF) / 1000 for r in locked]
    holds = [r[3] / 1000 for r in locked]
    print(message("faultbook-faults-locked", count=f"{len(locked) / n_frames:.1f}"))
    print(message("faultbook-line-lock-wait") + " " + spread(waits))
    print(message("faultbook-line-lock-hold") + " " + spread(holds))
    print(message("faultbook-per-frame-lock", waiting=f"{sum(waits) / 1000 / n_frames:.2f}", holding=f"{sum(holds) / 1000 / n_frames:.2f}"))
    unlocked = [r for r in rs if r[5] == 11]
    if unlocked:
        took = [r[3] / 1000 for r in unlocked]
        print(message("faultbook-faults-unlocked", count=f"{len(unlocked) / n_frames:.1f}"))
        print(message("faultbook-line-unlocked-time") + " " + spread(took))
        print(message("faultbook-per-frame-unlocked", ms=f"{sum(took) / 1000 / n_frames:.2f}", views=f"{sum(r[2] for r in unlocked) / len(unlocked):.2f}"))
    opened = [r for r in rs if r[5] == 7]
    if opened:
        print(message("faultbook-other-thread", count=f"{len(opened) / n_frames:.1f}", waits=spread([r[2] / 1000 for r in opened])))

    # By thread.
    by_thread = collections.defaultdict(lambda: [0, 0.0])
    for r in locked:
        by_thread[r[4]][0] += 1
        by_thread[r[4]][1] += ((r[2] & 0xFFFFFFFF) + r[3]) / 1e6
    for r in unlocked:
        by_thread[r[4]][0] += 1
        by_thread[r[4]][1] += r[3] / 1e6
    print(message("faultbook-line-threads"))
    for thread, (n, ms) in sorted(by_thread.items(), key=lambda t: -t[1][1])[:12]:
        print(message("faultbook-thread-row", thread=f"{thread:6d}", faults=f"{n / n_frames:6.1f}", ms=f"{ms / n_frames:6.2f}"))

    # Blocks that fault again and again: in how many frames each faulted.
    marks = [r[0] for r in frames]
    faulted_in = collections.defaultdict(set)
    for r in locked + unlocked:
        faulted_in[r[1]].add(bisect.bisect_right(marks, r[0]))
    hist = collections.Counter(len(f) for f in faulted_in.values())
    faults_of = collections.Counter(r[1] for r in locked + unlocked)
    print(message("faultbook-blocks", count=len(faulted_in)))
    for k in sorted(hist):
        blocks = [b for b, f in faulted_in.items() if len(f) == k]
        print(message("faultbook-blocks-row", frames=f"{k:3d}", blocks=f"{len(blocks):6d}", faults=f"{sum(faults_of[b] for b in blocks):7d}"))
    hot = [b for b, f in faulted_in.items() if len(f) * 4 >= n_frames * 3]
    print(message("faultbook-blocks-hot", blocks=len(hot), faults=f"{sum(faults_of[b] for b in hot) / n_frames:.1f}", total=f"{(len(locked) + len(unlocked)) / n_frames:.1f}"))

    # From a block's taking (made read-only) to its next fault: what a longer
    # rest (VICTORY_GUARD_REST) would leave out.
    taken_at = {}
    after = []
    for r in rs:
        if r[5] == 2:
            for b in range(r[1], max(r[2], r[1] + 1)):
                taken_at[b] = r[0]
        elif r[5] in (1, 11) and r[1] in taken_at:
            after.append(us(r[0] - taken_at.pop(r[1])))
    if after:
        edges = [1000, 3000, 10000, 30000, 100000]
        cum = [sum(1 for a in after if a < e) for e in edges]
        print(message("faultbook-line-fault-interval") + " " + spread(after))
        print("  " + ", ".join(message("faultbook-interval-bucket", ms=e // 1000, share=f"{100 * c / len(after):.0f}") for e, c in zip(edges, cum)))

    sites = collections.Counter(r[1] for r in rs if r[5] == 9)
    if sites:
        print(message("faultbook-line-sites") + " " + ", ".join(
            "%#x: %.1f" % (a, n / n_frames) for a, n in sites.most_common(10)))
    taken = sum(max(1, r[2] - r[1]) for r in rs if r[5] == 2)
    print(message("faultbook-read-only", blocks=f"{taken / n_frames:.1f}", views=f"{counts['alias'] / n_frames:.1f}", opened=f"{counts['ours'] / n_frames:.1f}"))


def main():
    parser = argparse.ArgumentParser(description=message("faultbook-help"))
    parser.add_argument("books", nargs="+")
    parser.add_argument("--freq", type=float, default=1e7, help=message("faultbook-freq"))
    args = parser.parse_args()
    for path in args.books:
        book(path, args.freq)
    return 0


if __name__ == "__main__":
    sys.exit(main())
