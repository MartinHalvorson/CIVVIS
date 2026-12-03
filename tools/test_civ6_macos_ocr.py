#!/usr/bin/env python3
"""Tests for the native screenshot OCR wrapper."""
import subprocess
import sys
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


if __name__ == "__main__":
    unittest.main()
