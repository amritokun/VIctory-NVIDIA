import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import perf_analyzer as analyzer


def meter(fps="30.0", frame="33.3", cpu="4.0", wait="2.0"):
    return (f"INFO victory_gpu::host: {fps} fps, {frame} ms/frame "
            f"({cpu} preparing: copies 1.0 ms 2.0 MB, textures 0.5 ms 1.0 MB; "
            f"{wait} on the GPU; 0.0 copying back 0.0 MB), 100 draws/frame\n")


FRAME = ("INFO victory_gpu::frame_times: frame times: 30 frames, median 33.0 ms, "
         "p95 40.0, p99 90.0, longest 90.0; 1 over 50 ms, 0 over 100 ms\n")
GPU = ("the card's own stamps per frame: 2.0 submissions, working inside their "
       "brackets 7.0 ms, between brackets 2.0 ms (includes unmeasured helpers "
       "and idle), the longest 5.0 ms, 0.0 samples skipped\n")


class AnalyzerTests(unittest.TestCase):
    def test_source_formats_and_window_statistics(self):
        run = analyzer.parse(["\x1b[32m" + meter() + "\x1b[0m",
                              meter("20.0", "50.0"), FRAME, GPU,
                              "preparing per frame, the submitting thread: 3.2 ms in its submissions:\n"])
        metrics, frames, warnings = run
        self.assertEqual(metrics["fps"], [30.0, 20.0])
        self.assertEqual(metrics["frame_ms"], [33.3, 50.0])
        self.assertEqual(metrics["cpu"], [4.0, 4.0])
        self.assertEqual(metrics["wait"], [2.0, 2.0])
        self.assertEqual(metrics["submit"], [3.2])
        self.assertEqual(metrics["gpu"], [7.0])
        self.assertEqual(frames, [(30, 33.0, 40.0, 90.0, 90.0, 1, 0)])
        self.assertFalse(warnings)
        report = "\n".join(analyzer.report("Baseline", run))
        self.assertIn("25.00 (2 windows)", report)
        self.assertIn("41.65 (2 windows)", report)
        self.assertIn("| 30 | 33.0 | 40.0 | 90.0 | 90.0 | 1 | 0 |", report)

    def test_malformed_numeric_and_truncated_records(self):
        meters = [meter(fps=value) for value in ("-1", "NaN", "inf", "3.0.0", "9" * 500)]
        run = analyzer.parse(meters + [
            "INFO fps: 999\n", meter().split(" copies")[0],
            FRAME.replace("1 over 50", "31 over 50"),
            FRAME.replace("p95 40.0", "p95 10.0"),
            GPU.split(", between")[0],
            GPU.replace("2.0 submissions", "0.0 submissions"),
            GPU.replace("0.0 samples skipped", "0.1 samples skipped"),
        ])
        metrics, frames, warnings = run
        self.assertEqual(metrics["fps"], [30.0])
        self.assertFalse(metrics["cpu"])
        self.assertFalse(metrics["gpu"])
        self.assertFalse(frames)
        self.assertEqual(sum(warnings.values()), 11)

    def test_invalid_thresholds_and_file_errors(self):
        script = Path(analyzer.__file__)
        for args in (["missing", "--regression", "nan"], ["missing", "--regression", "inf"],
                     ["missing", "--regression", "-1"], ["missing"]):
            with self.subTest(args=args):
                result = subprocess.run([sys.executable, "-I", str(script), *args],
                                        capture_output=True, text=True)
                self.assertEqual(result.returncode, 2)
                self.assertNotIn("Traceback", result.stderr)

    def test_compare_via_cli_and_protect_input(self):
        with tempfile.TemporaryDirectory() as temp:
            old, new, report = (Path(temp) / file for file in ("old.log", "new.log", "report.md"))
            old.write_text((meter() + FRAME + GPU) * 3, encoding="utf-8")
            new.write_text((meter("27.0", "37.0") + FRAME) * 3, encoding="utf-8")
            command = [sys.executable, "-I", analyzer.__file__, str(old), str(new)]
            result = subprocess.run(command, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0)
            self.assertIn("Comparison skipped", result.stdout)
            result = subprocess.run(command + ["--comparable", "--output", str(report)],
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, 0)
            output = report.read_text(encoding="utf-8")
            self.assertIn("30.00 to 27.00 (-10.0%) (potential regression)", output)
            self.assertIn("37.00 (+11.1%) (potential regression)", output)
            self.assertIn("GPU bracket execution (ms/frame): unavailable in one or both runs", output)
            contents = old.read_bytes()
            result = subprocess.run(command + ["--output", str(old)], capture_output=True, text=True)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(old.read_bytes(), contents)
            marker = Path(analyzer.__file__).resolve().parents[1] / ".victory-root"
            contents = marker.read_bytes()
            result = subprocess.run(command + ["--output", str(marker)],
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, 2)
            self.assertIn("outside the VIctory source tree", result.stderr)
            self.assertEqual(marker.read_bytes(), contents)

    def test_empty_sparse_flat_and_zero_baseline(self):
        empty = analyzer.parse([])
        self.assertIn("- No supported performance measurements found.",
                      analyzer.report("Baseline", empty))
        one = analyzer.parse([meter()])
        three = analyzer.parse([meter(cpu="0.0")] * 3)
        self.assertIn("insufficient coverage", "\n".join(analyzer.compare(one, three, 0, True)))
        self.assertNotIn("potential regression", "\n".join(analyzer.compare(three, three, 0, True)))
        candidate = analyzer.parse([meter()] * 3)
        self.assertIn("percentage unavailable", "\n".join(analyzer.compare(three, candidate, 5, True)))


    def test_submitting_thread_regression_requires_well_formed_records(self):
        prefix = "preparing per frame, the submitting thread:"
        timings = [f"{prefix} {value} ms in its submissions:\n" for value in (1, 9, 9, 9)]
        complete = analyzer.parse([meter()] * 4 + timings)
        truncated = analyzer.parse([meter()] * 4 + [prefix + "\n", *timings[1:]])
        self.assertIn("- Submitting thread work (ms/frame): 7.00 (4 windows)",
                      analyzer.report("Complete", complete))
        incomplete_report = analyzer.report("Truncated", truncated)
        self.assertIn("- Submitting thread work (ms/frame): 9.00 (3 windows)", incomplete_report)
        self.assertIn("- Skipped 1: malformed submitting thread timing", incomplete_report)

        for side, old, new in (("candidate", complete, truncated),
                               ("baseline", truncated, complete)):
            with self.subTest(malformed=side):
                comparison = analyzer.compare(old, new, 5, True)
                self.assertIn(
                    "- Submitting thread work (ms/frame): regression assessment "
                    "suppressed due to malformed submitting thread timing",
                    comparison,
                )
                self.assertFalse(any("potential regression" in line for line in comparison))

        restored = analyzer.compare(complete, complete, 5, True)
        self.assertIn("- Submitting thread work (ms/frame): 7.00 to 7.00 (+0.0%)", restored)

        slower_meter = analyzer.parse([meter("27.0", "37.0")] * 4 + [prefix, *timings[1:]])
        self.assertIn("- Presented FPS: 30.00 to 27.00 (-10.0%) (potential regression)",
                      analyzer.compare(complete, slower_meter, 5, True))

        # Submitting-thread timings can have a different cadence from the frame meter.
        faster_timings = [f"{prefix} 7 ms in its submissions:\n"] * 3
        slower_timings = [f"{prefix} 9 ms in its submissions:\n"] * 3
        faster_submit = analyzer.parse([meter()] * 4 + faster_timings)
        slower_submit = analyzer.parse([meter()] * 4 + slower_timings)
        self.assertIn("- Submitting thread work (ms/frame): 7.00 to 9.00 (+28.6%) "
                      "(potential regression)", analyzer.compare(faster_submit, slower_submit, 5, True))


if __name__ == "__main__":
    unittest.main()
