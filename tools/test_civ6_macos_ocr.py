#!/usr/bin/env python3
"""Tests for the native screenshot OCR wrapper."""
import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import macos_ocr  # noqa: E402


class RecognizeTimeoutTest(unittest.TestCase):
    shot = Path("/tmp/shot.png")

    def setUp(self):
        for mock in (
            patch.object(macos_ocr, "_native_binary", return_value=Path("/bin/false")),
            patch.object(macos_ocr, "_PREFER_FAST_CPU", False),
            patch.object(macos_ocr, "_PREFER_PORTABLE", None),
            patch.object(macos_ocr, "_SHARED_PORTABLE_CHECKED", False),
            patch.object(macos_ocr, "_PENDING_PORTABLE_WITNESS", False),
            patch.object(macos_ocr, "_portable_python", return_value=None),
        ):
            mock.start()
            self.addCleanup(mock.stop)

    def test_both_timed_out_vision_modes_are_ocr_unavailable(self):
        expired = subprocess.TimeoutExpired(cmd=["vision-ocr"], timeout=6)
        with patch.object(macos_ocr.subprocess, "run", side_effect=expired) as run:
            with self.assertRaises(macos_ocr.OCRUnavailable) as raised:
                macos_ocr.recognize(self.shot)
        self.assertIn("timed out", str(raised.exception))
        self.assertEqual(run.call_count, 2)
        self.assertFalse(macos_ocr._PREFER_FAST_CPU)
        for call in run.call_args_list:
            self.assertEqual(call.kwargs["timeout"], 6.0)

    def test_e5rt_device_failure_uses_fast_cpu_for_this_and_later_frames(self):
        failure = subprocess.CompletedProcess([], 1, "", 'e5rtError("compute failed", 13)')
        success = subprocess.CompletedProcess([], 0, '[{"text":"GAME DIFFICULTY"}]', "")
        with patch.object(macos_ocr.subprocess, "run", side_effect=[failure, success, success]) as run:
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "GAME DIFFICULTY"}])
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "GAME DIFFICULTY"}])
        self.assertEqual([c.args[0] for c in run.call_args_list], [
            ["/bin/false", str(self.shot)],
            ["/bin/false", str(self.shot), "--fast-cpu"],
            ["/bin/false", str(self.shot), "--fast-cpu"],
        ])

    def test_timeout_can_recover_but_normal_output_and_bad_images_do_not_retry(self):
        success = subprocess.CompletedProcess([], 0, '[{"text":"Deity"},0]', "")
        failure = subprocess.CompletedProcess([], 1, "", "bad image")
        with patch.object(macos_ocr.subprocess, "run", return_value=success) as run:
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Deity"}])
            self.assertEqual(run.call_count, 1)
        with patch.object(macos_ocr.subprocess, "run", return_value=failure) as run:
            with self.assertRaisesRegex(macos_ocr.OCRUnavailable, "bad image"):
                macos_ocr.recognize(self.shot)
            self.assertEqual(run.call_count, 1)
        expired = subprocess.TimeoutExpired(cmd=["vision-ocr"], timeout=6)
        with patch.object(macos_ocr.subprocess, "run", side_effect=[expired, success]) as run:
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Deity"}])
            self.assertEqual(run.call_count, 2)

    def test_device_failure_prefers_exact_alternate_over_fast_vision(self):
        python = Path("/alt/bin/python")
        expired = subprocess.TimeoutExpired(cmd=["vision-ocr"], timeout=6)
        success = subprocess.CompletedProcess([], 0, '[{"text":"Prince"}]', "")
        with patch.object(macos_ocr, "_portable_python", return_value=python), \
                patch.object(macos_ocr.subprocess, "run", side_effect=[expired, success, success]) as run:
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Prince"}])
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Prince"}])
        self.assertEqual(macos_ocr._PREFER_PORTABLE, python)
        self.assertFalse(macos_ocr._PREFER_FAST_CPU)
        first, second, third = [c.args[0] for c in run.call_args_list]
        self.assertEqual(first, ["/bin/false", str(self.shot)])
        self.assertEqual(second, [str(python), str(Path(macos_ocr.__file__).with_name("portable_ocr.py")), str(self.shot)])
        self.assertEqual(second, third)
        self.assertTrue(all(c.kwargs["timeout"] == 6.0 for c in run.call_args_list))

    def test_failed_optional_reader_does_not_prevent_fast_vision(self):
        python = Path("/alt/bin/python")
        expired = subprocess.TimeoutExpired(cmd=["vision-ocr"], timeout=6)
        success = subprocess.CompletedProcess([], 0, '[{"text":"Deity"}]', "")
        with patch.object(macos_ocr, "_portable_python", return_value=python), \
                patch.object(macos_ocr.subprocess, "run", side_effect=[expired, OSError("missing"), success]) as run:
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Deity"}])
        self.assertIsNone(macos_ocr._PREFER_PORTABLE)
        self.assertTrue(macos_ocr._PREFER_FAST_CPU)
        self.assertEqual(run.call_args.args[0], ["/bin/false", str(self.shot), "--fast-cpu"])


class RecentReaderTest(unittest.TestCase):
    shot = Path("/tmp/shot.png")
    valid = subprocess.CompletedProcess([], 0, '[{"text":"Deity"}]', "")
    blank = subprocess.CompletedProcess([], 0, '[]', "")
    expired = subprocess.TimeoutExpired(cmd=["vision-ocr"], timeout=6)

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.python = Path(folder.name) / "bin/python"
        self.marker = macos_ocr._portable_hint_path(self.python)
        for fixture in (
            patch.object(macos_ocr.sys, "platform", "darwin"),
            patch.object(macos_ocr, "_native_binary", return_value=Path("/bin/false")),
            patch.object(macos_ocr, "_portable_python", return_value=self.python),
            patch.object(macos_ocr, "_PREFER_FAST_CPU", False),
            patch.object(macos_ocr, "_PREFER_PORTABLE", None),
            patch.object(macos_ocr, "_SHARED_PORTABLE_CHECKED", False),
            patch.object(macos_ocr, "_PENDING_PORTABLE_WITNESS", False),
        ):
            fixture.start()
            self.addCleanup(fixture.stop)

    def test_next_process_starts_with_the_verified_reader_without_extending_the_hint(self):
        with patch.object(macos_ocr.subprocess, "run", side_effect=[self.expired, self.blank, self.valid]):
            self.assertEqual(macos_ocr.recognize(self.shot), [])
            self.assertFalse(self.marker.exists())
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Deity"}])
        self.assertTrue(self.marker.is_file())
        earlier = time.time() - 30
        os.utime(self.marker, (earlier, earlier))
        stamp = self.marker.stat().st_mtime_ns
        macos_ocr._PREFER_PORTABLE = None
        macos_ocr._SHARED_PORTABLE_CHECKED = False
        with patch.object(macos_ocr.subprocess, "run", return_value=self.valid) as run:
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Deity"}])
            self.assertEqual(run.call_count, 1)
            self.assertEqual(run.call_args.args[0][0], str(self.python))
        self.assertEqual(self.marker.stat().st_mtime_ns, stamp)

    def test_an_expired_or_future_hint_starts_with_accurate_vision(self):
        for age in (macos_ocr._PORTABLE_HINT_SECONDS + 3, -30):
            self.marker.touch()
            saved = time.time() - age
            os.utime(self.marker, (saved, saved))
            macos_ocr._SHARED_PORTABLE_CHECKED = False
            with patch.object(macos_ocr.subprocess, "run", return_value=self.valid) as run:
                self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Deity"}])
                self.assertEqual(run.call_count, 1)
                self.assertEqual(run.call_args.args[0], ["/bin/false", str(self.shot)])

    def test_a_failed_remembered_reader_is_forgotten_and_accurate_vision_retries(self):
        self.marker.touch()
        with patch.object(macos_ocr.subprocess, "run", side_effect=[OSError("gone"), self.valid]) as run:
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Deity"}])
            self.assertEqual(run.call_args.args[0], ["/bin/false", str(self.shot)])
        self.assertFalse(self.marker.exists())

    def test_unwritable_hint_cannot_break_the_ocr_fallback(self):
        with patch.object(macos_ocr.subprocess, "run", side_effect=[self.expired, self.valid]), \
                patch.object(macos_ocr.os, "replace", side_effect=PermissionError("read only")):
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Deity"}])
        self.assertFalse(self.marker.exists())
        self.assertEqual(list(self.marker.parent.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
