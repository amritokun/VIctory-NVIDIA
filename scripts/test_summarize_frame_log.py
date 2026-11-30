"""Exercise the diagnostic frame report with generated samples only."""

from pathlib import Path
import runpy
import unittest


SCRIPT = Path(__file__).with_name("summarize-frame-log.py")
summarize = runpy.run_path(str(SCRIPT))["summarize"]


def frame(stamp, fps, milliseconds, preparing, draws, building):
    return (
        f"{stamp} INFO {fps} fps, {milliseconds} ms/frame "
        f"({preparing} preparing: synthetic), {draws} draws/frame, "
        f"dropped 20 without a host pipeline ({building} being made)"
    )


def room(stamp, reserve, state):
    return (
        f"{stamp} INFO the texture queue's room: allocated + {reserve} MB kept for render targets "
        f"= 300 MB against a line of 500 MB: {state}"
    )


def uploads(stamp, skipped):
    return f"{stamp} INFO frame account per frame: texture uploads: 7 recorded, {skipped} left out"


class FrameSummaryTest(unittest.TestCase):
    def test_bounds_are_relative_to_first_sample_and_end_is_exclusive(self):
        report = summarize([
            frame("2026-01-01T00:00:00Z", 10, 100, 11, 30, 0),
            frame("2026-01-01T00:00:01Z", 6, 170, 40, 1000, 0),
            frame("2026-01-01T00:00:02Z", 4, 250, 90, 1200, 3),
            frame("2026-01-01T00:00:03Z", 2, 500, 99, 1120, 0),
        ], start=1, end=3)
        self.assertEqual(report["samples"], 2)
        self.assertEqual(report["median_fps"], 5.0)
        self.assertEqual(report["median_frame_ms"], 210.0)
        self.assertEqual(report["median_prepare_ms"], 65.0)
        self.assertEqual(report["slow_samples"], 1)
        self.assertEqual(report["slow_samples_with_zero_pipelines_building"], 0)

    def test_budget_and_uploads_require_a_close_timestamp(self):
        # Three world samples, of which two are slow, and independent logs
        # just inside/outside the matching window. Input lines can interleave.
        report = summarize([
            frame("2026-01-01T00:00:00Z", 4, 250, 85, 1500, 0),
            room("2026-01-01T00:00:00.499Z", 75, "no room for another upload"),
            uploads("2026-01-01T00:01:59.800Z", 11),
            frame("2026-01-01T00:01:00Z", 5, 200, 80, 1400, 2),
            room("2026-01-01T00:01:00.501Z", 500, "no room for another upload"),
            uploads("2026-01-01T00:00:59.700Z", 3),
            frame("2026-01-01T00:02:00Z", 8, 125, 30, 1300, 0),
            room("2026-01-01T00:02:00.100Z", 95, "room left"),
            "not-a-timestamp INFO frame account per frame: texture uploads: 1 recorded, 99 left out",
        ])
        self.assertEqual(report["samples"], 3)
        self.assertEqual(report["budget_samples"], 2)
        self.assertEqual(report["median_target_reserve_mb"], 85)
        self.assertEqual(report["slow_samples"], 2)
        self.assertEqual(report["slow_samples_with_zero_pipelines_building"], 1)
        self.assertEqual(report["slow_samples_with_budget"], 1)
        self.assertEqual(report["slow_samples_with_texture_queue_blocked"], 1)
        self.assertEqual(report["slow_samples_with_upload_counts"], 1)
        self.assertEqual(report["median_slow_uploads_left_out"], 3)

    def test_no_matching_samples_does_not_invent_metrics(self):
        self.assertEqual(summarize(["not a frame sample"]), {"samples": 0})
        self.assertEqual(summarize([
            frame("2026-01-01T00:00:00Z", 10, 100, 11, 999, 0),
        ]), {"samples": 0})


if __name__ == "__main__":
    unittest.main()
