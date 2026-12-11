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
            patch.object(macos_ocr, "_COLD_START", None),
            patch.object(macos_ocr, "_COLD_START_SPENT", True),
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


class _Child:
    """A background reader that is still loading until `code` is set."""

    def __init__(self):
        self.code = None
        self.killed = False

    def poll(self):
        return self.code

    def kill(self):
        self.killed = True
        self.code = -9

    def wait(self, timeout=None):
        return self.code


class ColdStartTest(unittest.TestCase):
    """A reader that is only cold is allowed to finish, off the caller's clock.

    Live 2026-12-11: the first accurate call took 25.5 s, the six-second limit
    stopped it on every launch, and each of five launches fell to fast Vision.
    """

    expired = subprocess.TimeoutExpired(cmd=["vision-ocr"], timeout=6)
    fast = subprocess.CompletedProcess([], 0, '[{"text":"Klng"}]', "")
    accurate = subprocess.CompletedProcess([], 0, '[{"text":"King"}]', "")

    def setUp(self):
        self.cache = tempfile.TemporaryDirectory()
        self.addCleanup(self.cache.cleanup)
        self.binary = Path(self.cache.name) / "vision-ocr"
        self.shot = Path(self.cache.name) / "shot.png"
        self.shot.write_bytes(b"frame")
        self.child = _Child()
        for mock in (
            patch.object(macos_ocr, "_native_binary", return_value=self.binary),
            patch.object(macos_ocr, "_PREFER_FAST_CPU", False),
            patch.object(macos_ocr, "_PREFER_PORTABLE", None),
            patch.object(macos_ocr, "_SHARED_PORTABLE_CHECKED", False),
            patch.object(macos_ocr, "_PENDING_PORTABLE_WITNESS", False),
            patch.object(macos_ocr, "_portable_python", return_value=None),
            patch.object(macos_ocr, "_COLD_START", None),
            patch.object(macos_ocr, "_COLD_START_IMAGE", None),
            patch.object(macos_ocr, "_COLD_START_SPENT", False),
            patch.object(macos_ocr.atexit, "register"),
        ):
            mock.start()
            self.addCleanup(mock.stop)
        self.real_popen = subprocess.Popen
        popen = patch.object(macos_ocr.subprocess, "Popen", return_value=self.child)
        self.popen = popen.start()
        self.addCleanup(popen.stop)

    def test_a_timed_out_reader_finishes_its_load_and_is_used_again(self):
        with patch.object(macos_ocr.subprocess, "run",
                          side_effect=[self.expired, self.fast, self.fast, self.accurate]) as run:
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Klng"}])
            # Its own copy of the frame, and no pipe a long answer could fill.
            command = self.popen.call_args.args[0]
            self.assertEqual(command[0], str(self.binary))
            self.assertNotEqual(command[1], str(self.shot))
            self.assertEqual(Path(command[1]).read_bytes(), b"frame")
            self.assertEqual(self.popen.call_args.kwargs["stdout"], subprocess.DEVNULL)
            # Still loading: fast Vision serves the frame, at no cost in waiting.
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Klng"}])
            self.child.code = 0
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "King"}])
        self.assertEqual([call.args[0][2:] for call in run.call_args_list],
                         [[], ["--fast-cpu"], ["--fast-cpu"], []])
        self.assertFalse(macos_ocr._PREFER_FAST_CPU)
        self.assertFalse(Path(command[1]).exists())

    def test_a_reader_that_times_out_again_is_blocked_and_gets_no_second_load(self):
        with patch.object(macos_ocr.subprocess, "run",
                          side_effect=[self.expired, self.fast, self.expired, self.fast, self.fast]):
            macos_ocr.recognize(self.shot)
            self.child.code = 0
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Klng"}])
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Klng"}])
        self.assertEqual(self.popen.call_count, 1)
        self.assertTrue(macos_ocr._PREFER_FAST_CPU)

    def test_a_load_that_fails_or_outlives_its_ceiling_leaves_fast_vision_in_place(self):
        with patch.object(macos_ocr.subprocess, "run",
                          side_effect=[self.expired, self.fast, self.fast]):
            macos_ocr.recognize(self.shot)
            with patch.object(macos_ocr, "_COLD_START_CEILING", 0.0):
                self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Klng"}])
        self.assertTrue(self.child.killed)
        self.assertIsNone(macos_ocr._COLD_START)
        self.assertTrue(macos_ocr._PREFER_FAST_CPU)
        with patch.object(macos_ocr, "_PREFER_FAST_CPU", False), \
             patch.object(macos_ocr, "_COLD_START_SPENT", False), \
             patch.object(macos_ocr.subprocess, "run",
                          side_effect=[self.expired, self.fast, self.fast]):
            failed = _Child()
            self.popen.return_value = failed
            macos_ocr.recognize(self.shot)
            failed.code = 1
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Klng"}])
            self.assertTrue(macos_ocr._PREFER_FAST_CPU)

    def test_a_device_failure_is_not_a_cold_reader(self):
        failure = subprocess.CompletedProcess([], 1, "", 'e5rtError("compute failed", 13)')
        with patch.object(macos_ocr.subprocess, "run", side_effect=[failure, self.fast]):
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Klng"}])
        self.popen.assert_not_called()

    def test_a_frame_that_cannot_be_copied_starts_nothing(self):
        self.shot.unlink()
        with patch.object(macos_ocr.subprocess, "run", side_effect=[self.expired, self.fast]):
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Klng"}])
        self.popen.assert_not_called()
        self.assertIsNone(macos_ocr._COLD_START)

    def test_a_real_reader_that_is_slow_once_is_accurate_from_then_on(self):
        self.popen.side_effect = self.real_popen  # a reader that takes 2 s, once
        self.binary.write_text(
            "#!/bin/sh\n"
            "case \"$*\" in *--fast-cpu*) echo '[{\"text\":\"Klng\"}]'; exit 0;; esac\n"
            "if [ ! -e \"$0.warm\" ]; then sleep 2; : > \"$0.warm\"; fi\n"
            "echo '[{\"text\":\"King\"}]'\n")
        self.binary.chmod(0o755)
        with patch.object(macos_ocr, "_BACKEND_TIMEOUT", 1.0):
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "Klng"}])
            child = macos_ocr._COLD_START
            self.assertIsNotNone(child)
            self.addCleanup(macos_ocr._stop_cold_start)
            child.wait(timeout=30)
            self.assertEqual(macos_ocr.recognize(self.shot), [{"text": "King"}])
        self.assertIsNone(macos_ocr._COLD_START)
        self.assertEqual(sorted(path.name for path in Path(self.cache.name).iterdir()),
                         ["shot.png", "vision-ocr", "vision-ocr.warm"])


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
            patch.object(macos_ocr, "_COLD_START", None),
            patch.object(macos_ocr, "_COLD_START_SPENT", True),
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
