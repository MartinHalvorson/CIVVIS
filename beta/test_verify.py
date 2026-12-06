#!/usr/bin/env python3
"""Focused contracts for the published browser verifier."""

import os
import pathlib
import queue
import re
import socket
import subprocess
import sys
import threading
import time
import unittest
from unittest import mock

import verify


class WorkflowScriptsTests(unittest.TestCase):
    """A workflow step that runs `./beta/verify.py` runs the file itself, so
    the file has to be executable in the tree the runner checks out. On
    2026-12-06 a change to `verify.py` was written to a new file and moved
    over the old one, which left it 0644: every publish failed at "Check the
    stable lane plays" with `Permission denied`, and no pull request's
    checks had run that step to see it."""

    ROOT = pathlib.Path(__file__).resolve().parent.parent

    def committed_mode(self, path: str) -> str:
        """The mode git holds for `path`, which is what a runner checks out;
        the file's own where this is not a checkout."""
        try:
            listed = subprocess.run(
                ["git", "ls-files", "--stage", "--", path],
                cwd=self.ROOT, capture_output=True, text=True, timeout=30, check=True,
            ).stdout.split()
        except (OSError, subprocess.SubprocessError):
            listed = []
        if listed:
            return listed[0]
        return "100755" if os.access(self.ROOT / path, os.X_OK) else "100644"

    def test_every_script_a_workflow_runs_by_its_path_is_executable(self):
        named = set()
        for workflow in sorted((self.ROOT / ".github" / "workflows").glob("*.yml")):
            named.update(re.findall(
                r"(?<![\w./])\./((?:beta|tools)/[\w./-]+\.(?:py|sh|mjs))",
                workflow.read_text(encoding="utf-8"),
            ))
        self.assertIn("beta/verify.py", named, "the publish workflows no longer run ./beta/verify.py by its path")
        self.assertIn("beta/publish.sh", named)
        for path in sorted(named):
            with self.subTest(path=path):
                self.assertEqual(
                    self.committed_mode(path), "100755",
                    f"a workflow runs ./{path}, and the file is not executable",
                )


class DevtoolsTransportTests(unittest.TestCase):
    HANDSHAKE = b"HTTP/1.1 101 Switching Protocols\r\n\r\n"

    def test_idle_reads_do_not_discard_a_split_frame(self):
        transport = mock.Mock()
        transport.recv.side_effect = [
            self.HANDSHAKE,
            socket.timeout("idle before a frame"),
            b"\x81\x04a",
            socket.timeout("idle within a frame"),
            b"bcd",
        ]
        with mock.patch.object(verify.socket, "create_connection", return_value=transport) as connect:
            connection = verify.WebSocket("ws://127.0.0.1:9222/devtools/test")
        connect.assert_called_once_with(("127.0.0.1", 9222), timeout=30)
        self.assertEqual(connection.recv(), "abcd")

    def connect(self):
        client, peer = socket.socketpair()
        self.addCleanup(client.close)
        self.addCleanup(peer.close)
        peer.settimeout(2)
        peer.sendall(self.HANDSHAKE)
        with mock.patch.object(verify.socket, "create_connection", return_value=client):
            connection = verify.Devtools("ws://127.0.0.1/devtools/test")
        self.assertIn(b"Upgrade: websocket", peer.recv(4096))
        return connection, peer

    def test_eof_wakes_a_pending_call_and_future_calls_fail_immediately(self):
        connection, peer = self.connect()
        completed = queue.Queue()

        def evaluate():
            try:
                completed.put(connection.call("Runtime.evaluate"))
            except Exception as error:
                completed.put(error)

        threading.Thread(target=evaluate, daemon=True).start()
        self.assertTrue(peer.recv(4096))
        peer.shutdown(socket.SHUT_RDWR)
        error = completed.get(timeout=2)
        self.assertIsInstance(error, RuntimeError)
        self.assertIn("Runtime.evaluate: debugging connection closed", str(error))
        self.assertIn("closed the debugging socket", str(error.__cause__))
        self.assertFalse(connection.answers)
        with self.assertRaisesRegex(RuntimeError, "Page.screencastFrameAck.*closed"):
            connection.call("Page.screencastFrameAck", wait=False)

    def test_deadline_drops_the_pending_command_without_breaking_the_socket(self):
        connection, _ = self.connect()
        box = mock.Mock()
        box.get.side_effect = queue.Empty
        with mock.patch.object(verify.queue, "Queue", return_value=box):
            with self.assertRaisesRegex(RuntimeError, "Runtime.evaluate never answered"):
                connection.call("Runtime.evaluate")
        box.get.assert_called_once_with(timeout=60)
        self.assertFalse(connection.answers)
        self.assertTrue(connection.alive)


def map_report(
    *, full_frames=1, patch_frames=1, full_tiles=100, patch_tiles=5,
    full_bytes=1_000, patch_bytes=100,
):
    return {
        "fullMapFrames": full_frames,
        "patchFrames": patch_frames,
        "fullMapTiles": full_tiles,
        "patchTiles": patch_tiles,
        "fullMapBytes": full_bytes,
        "patchBytes": patch_bytes,
    }


class UncaughtTests(unittest.TestCase):
    def test_a_thrown_error_fails_and_a_warning_does_not(self):
        thrown = "TypeError: bad value\n    at tone (app_moments.js:41:17)"
        self.assertEqual(verify.uncaught_problems(["a warning", "another"]), [])
        problems = verify.uncaught_problems(["a warning", thrown, thrown])
        self.assertEqual(len(problems), 1)
        self.assertIn("threw 2 time(s)", problems[0])
        self.assertIn("TypeError: bad value", problems[0])

    def test_the_check_runs_with_sound_on(self):
        source = open(verify.__file__, encoding="utf-8").read()
        self.assertIn('"--autoplay-policy=no-user-gesture-required"', source)

    def test_the_check_builds_no_audio_context(self):
        # On a runner with no sound device this hung and failed every deploy.
        source = open(verify.__file__, encoding="utf-8").read()
        self.assertNotIn("await Promise.race", source)


class MapCanvasTests(unittest.TestCase):
    def test_the_painted_check_reads_the_map_canvas_by_id(self):
        # The first canvas in the document became the WebGL surface under the
        # map, which has no 2D context: every publish failed with -1 colours.
        self.assertIn("document.getElementById('map')", verify.MAP_CANVAS_COLOURS_JS)
        self.assertNotIn("querySelector('canvas')", verify.MAP_CANVAS_COLOURS_JS)

    def test_the_viewer_still_names_its_map_canvas(self):
        index = verify.pathlib.Path(verify.__file__).resolve().parent.parent
        html = (index / "web" / "index.html").read_text(encoding="utf-8")
        self.assertEqual(html.count('<canvas id="map">'), 1)


class MapDeliveryTests(unittest.TestCase):
    def test_current_lane_requires_a_patch(self):
        problems = verify.map_delivery_problems(
            map_report(patch_frames=0, patch_tiles=0, patch_bytes=0)
        )
        self.assertEqual(
            problems,
            ["the browser never received a map patch after its first frame"],
        )

    def test_pinned_stable_lane_may_predate_patches(self):
        problems = verify.map_delivery_problems(
            map_report(patch_frames=0, patch_tiles=0, patch_bytes=0),
            allow_legacy_full_map=True,
        )
        self.assertEqual(problems, [])

    def test_every_lane_still_requires_an_initial_complete_map(self):
        problems = verify.map_delivery_problems(
            map_report(full_frames=0, full_tiles=0, patch_frames=0),
            allow_legacy_full_map=True,
        )
        self.assertEqual(
            problems,
            ["the browser never received its initial complete map"],
        )

    def test_inefficient_patches_are_never_exempt(self):
        problems = verify.map_delivery_problems(
            map_report(patch_tiles=100, patch_bytes=1_000),
            allow_legacy_full_map=True,
        )
        self.assertEqual(len(problems), 2)
        self.assertIn("tiles per frame", problems[0])
        self.assertIn("bytes per frame", problems[1])

    def test_compact_patches_pass(self):
        self.assertEqual(verify.map_delivery_problems(map_report()), [])


def alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def gone_within(pid: int, seconds: float) -> bool:
    deadline = time.time() + seconds
    while alive(pid) and time.time() < deadline:
        time.sleep(0.2)
    return not alive(pid)


@unittest.skipIf(sys.platform == "win32", "Windows ties a child to us with a job object instead")
class TetherTests(unittest.TestCase):
    """A child is tethered to the process that started it, however that
    process ends (operator 2026-11-29, of the headless browsers four killed
    checks had left running for days: "please invsetigate all the magnifying
    glassres appearing in the menu bar up top")."""

    HOLDER = (
        "import subprocess, sys, time; sys.path.insert(0, sys.argv[1]); import verify; "
        "child = subprocess.Popen(['sleep', '300']); dog = verify.tether(child); "
        "print(child.pid, dog, flush=True); child.wait(); time.sleep(300)"
    )

    def holder(self):
        here = pathlib.Path(__file__).resolve().parent
        process = subprocess.Popen([sys.executable, "-c", self.HOLDER, str(here)], stdout=subprocess.PIPE, text=True)
        child, dog = (int(part) for part in process.stdout.readline().split())
        process.stdout.close()
        self.addCleanup(lambda: [os.kill(pid, 9) for pid in (child, dog, process.pid) if alive(pid)])
        return process, child, dog

    def test_a_child_outlives_no_process_killed_outright(self):
        process, child, dog = self.holder()
        self.assertTrue(alive(child) and alive(dog))
        # SIGKILL: no finally, no atexit, nothing of ours runs.
        process.kill()
        process.wait()
        self.assertTrue(gone_within(child, 10), "the child outlived the process that tethered it")
        self.assertTrue(gone_within(dog, 5), "the watchdog stayed after its work was done")

    def test_a_child_that_ends_first_ends_its_watchdog_and_nothing_else(self):
        # The process that started it waits for it, as a check does once it
        # has ended its browser.
        process, child, dog = self.holder()
        os.kill(child, 15)
        self.assertTrue(gone_within(dog, 5), "the watchdog stayed after its child ended")
        self.assertTrue(alive(process.pid))
        process.kill()
        process.wait()

    def test_a_pid_handed_to_another_program_is_left_alone(self):
        # The watchdog ends only a process that is still the program it was
        # given: here the name it holds is not the child's.
        child = subprocess.Popen(["sleep", "300"])
        self.addCleanup(lambda: (child.kill(), child.wait()))
        dog = subprocess.Popen(["/bin/sh", "-c", verify._WATCH, "tether", "999999", str(child.pid), "nothing-of-that-name"],
                               start_new_session=True)
        dog.wait(timeout=10)
        self.assertTrue(alive(child.pid))


if __name__ == "__main__":
    unittest.main()
