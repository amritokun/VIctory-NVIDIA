#!/usr/bin/env python3
"""Summarize VIctory performance log aggregates and compare two runs."""

import argparse
import math
import re
import sys
from collections import Counter
from pathlib import Path
from statistics import mean

NUMBER = r"([0-9]{1,24}(?:\.[0-9]{1,24})?)"
METER_START = re.compile(r"(?<!\S)\S+ fps,\s*\S+\s*ms/frame\b")
METER = re.compile(NUMBER + r" fps, " + NUMBER + r" ms/frame(?=\s|$)")
METER_TIMING = re.compile(
    r" \(" + NUMBER + r" preparing: [^;\r\n]+;\s*"
    + NUMBER + r" on the GPU;"
)
FRAME = re.compile(
    r"frame times: ([0-9]{1,12}) frames, median " + NUMBER + r" ms, p95 "
    + NUMBER + r", p99 " + NUMBER + r", longest " + NUMBER
    + r"; ([0-9]{1,12}) over 50 ms, ([0-9]{1,12}) over 100 ms\s*$"
)
SPLIT = re.compile(
    r"preparing per frame, the submitting thread: " + NUMBER + r" ms in its submissions:"
)
GPU = re.compile(
    r"the card's own stamps per frame: " + NUMBER
    + r" submissions, working inside their brackets " + NUMBER
    + r" ms, between brackets " + NUMBER
    + r" ms \(includes unmeasured helpers and idle\), the longest "
    + NUMBER + r" ms, " + NUMBER + r" samples skipped\s*$"
)
ANSI = re.compile(r"\x1b\[[0-9;]*m")

# Each value is an aggregate from one reporting window.
METRICS = (
    ("fps", "Presented FPS", False),
    ("frame_ms", "Frame time (ms/frame)", True),
    ("cpu", "CPU preparation (ms/frame)", True),
    ("wait", "CPU wait for GPU (ms/frame)", True),
    ("submit", "Submitting thread work (ms/frame)", True),
    ("gpu", "GPU bracket execution (ms/frame)", True),
)
MIN_WINDOWS = 3
MALFORMED_SUBMIT_TIMING = "malformed submitting thread timing"


def parse(lines):
    metrics = {key: [] for key, _, _ in METRICS}
    frames = []
    warnings = Counter()
    for raw in lines:
        line = ANSI.sub("", raw)
        start = METER_START.search(line)
        if start:
            meter = METER.match(line, start.start())
            if not meter:
                warnings["malformed frame meter"] += 1
                continue
            fps, frame_ms = map(float, meter.groups())
            # The source rounds both fields to tenths. Zero can be legitimate.
            metrics["fps"].append(fps)
            metrics["frame_ms"].append(frame_ms)
            tail = line[meter.end():]
            timing = METER_TIMING.match(tail)
            if timing:
                cpu, wait = map(float, timing.groups())
                metrics["cpu"].append(cpu)
                metrics["wait"].append(wait)
            elif tail.startswith(" ("):
                warnings["incomplete or malformed meter timing"] += 1
        elif "frame times:" in line:
            match = FRAME.search(line)
            if match:
                count, median, p95, p99, longest, over50, over100 = match.groups()
                count, over50, over100 = map(int, (count, over50, over100))
                median, p95, p99, longest = map(float, (median, p95, p99, longest))
                if 0 <= over100 <= over50 <= count and count and median <= p95 <= p99 <= longest:
                    frames.append((count, median, p95, p99, longest, over50, over100))
                    continue
            warnings["malformed frame timing window"] += 1
        elif "preparing per frame, the submitting thread:" in line:
            match = SPLIT.search(line)
            if match:
                metrics["submit"].append(float(match[1]))
            else:
                warnings[MALFORMED_SUBMIT_TIMING] += 1
        elif "the card's own stamps per frame:" in line:
            match = GPU.search(line)
            if not match:
                warnings["incomplete or malformed GPU timestamps"] += 1
            elif float(match[1]) == 0 or float(match[5]) > 0:
                warnings["GPU window with no confirmed submissions or with skipped samples"] += 1
            else:
                metrics["gpu"].append(float(match[2]))
    return metrics, frames, warnings


def report(label, run):
    metrics, frames, warnings = run
    out = [f"## {label}", "", "Equal weight mean of reported windows.", ""]
    for key, name, _ in METRICS:
        values = metrics[key]
        value = f"{mean(values):.2f} ({len(values)} windows)" if values else "unavailable"
        out.append(f"- {name}: {value}")
    if frames:
        out.extend([
            "",
            "Frame timing statistics reported by VIctory for each window (ms).",
            "",
            "| Intervals | Median | p95 | p99 | Longest | >50 ms | >100 ms |",
            "| ---: | ---: | ---: | ---: | ---: | ---: | ---: |",
        ])
        for count, median, p95, p99, longest, over50, over100 in frames:
            out.append(
                f"| {count} | {median:.1f} | {p95:.1f} | {p99:.1f} | "
                f"{longest:.1f} | {over50} | {over100} |"
            )
    else:
        out.append("- Frame timing windows: unavailable")
    if warnings:
        out.extend(f"- Skipped {count}: {reason}" for reason, count in warnings.items())
    if not frames and not any(metrics.values()):
        out.append("- No supported performance measurements found.")
    return out


def compare(baseline, candidate, threshold, comparable):
    out = ["## Comparison", ""]
    if not comparable:
        return out + ["Comparison skipped. Confirm matching capture conditions with --comparable."]
    out.extend([
        "Threshold flags are descriptive. Confirm changes with repeated matched runs.",
        "",
    ])
    for key, label, higher_is_worse in METRICS:
        old, new = baseline[0][key], candidate[0][key]
        if key == "submit" and (
            baseline[2][MALFORMED_SUBMIT_TIMING] or candidate[2][MALFORMED_SUBMIT_TIMING]
        ):
            result = "regression assessment suppressed due to malformed submitting thread timing"
        elif not old or not new:
            result = "unavailable in one or both runs"
        elif min(len(old), len(new)) < MIN_WINDOWS:
            result = f"insufficient coverage ({len(old)} vs {len(new)} windows)"
        elif key in {"cpu", "wait", "gpu"} and (
            len(old) != len(baseline[0]["fps"]) or len(new) != len(candidate[0]["fps"])
        ):
            result = "incomplete timing coverage relative to the frame meter"
        else:
            before, after = mean(old), mean(new)
            result = f"{before:.2f} to {after:.2f}"
            if before == 0:
                result += " (percentage unavailable for a zero baseline)"
            else:
                change = (after - before) / before * 100
                worse = after < before if not higher_is_worse else after > before
                flag = " (potential regression)" if worse and abs(change) >= threshold else ""
                result += f" ({change:+.1f}%){flag}"
        out.append(f"- {label}: {result}")
    return out


def repository_root():
    directory = Path(__file__).resolve().parent
    for candidate in (directory, *directory.parents):
        if (candidate / ".victory-root").is_file():
            return candidate
    return None


def inside(path, directory):
    try:
        path.resolve().relative_to(directory)
        return True
    except ValueError:
        return False


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", nargs="?", type=Path)
    parser.add_argument("-o", "--output", type=Path)
    parser.add_argument("--comparable", action="store_true", help="confirm matched capture conditions")
    parser.add_argument("--regression", type=float, default=5.0, help="worsening threshold in percent")
    args = parser.parse_args(argv)
    if not math.isfinite(args.regression) or args.regression < 0:
        parser.error("--regression must be finite and non-negative")
    inputs = [args.baseline]
    if args.candidate is not None:
        inputs.append(args.candidate)
    try:
        if args.output is not None:
            root = repository_root()
            if root is not None and inside(args.output, root):
                parser.error("--output must be outside the VIctory source tree")
            for path in inputs:
                if args.output.resolve() == path.resolve() or (
                    args.output.exists() and args.output.samefile(path)
                ):
                    parser.error("--output must differ from the input logs")
        runs = []
        for path in inputs:
            with path.open(encoding="utf-8-sig", errors="replace") as log:
                runs.append(parse(log))
        lines = ["# VIctory performance analysis", "", *report("Baseline", runs[0])]
        if len(runs) == 2:
            lines.extend(["", *report("Candidate", runs[1]), "",
                          *compare(*runs, args.regression, args.comparable)])
        output = "\n".join(lines) + "\n"
        if args.output is None:
            print(output, end="")
        else:
            args.output.write_text(output, encoding="utf-8")
        return 0
    except OSError as error:
        print(f"perf_analyzer: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
