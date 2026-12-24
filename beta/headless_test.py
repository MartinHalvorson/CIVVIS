#!/usr/bin/env python3
"""The headless Chrome the site's checks open their pages in (`beta/headless.py`)."""

import os
import pathlib
import queue
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

import headless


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
        with mock.patch.object(headless.socket, "create_connection", return_value=transport) as connect:
            connection = headless.WebSocket("ws://127.0.0.1:9222/devtools/test")
        connect.assert_called_once_with(("127.0.0.1", 9222), timeout=30)
        self.assertEqual(connection.recv(), "abcd")

    def connect(self):
        client, peer = socket.socketpair()
        self.addCleanup(client.close)
        self.addCleanup(peer.close)
        peer.settimeout(2)
        peer.sendall(self.HANDSHAKE)
        with mock.patch.object(headless.socket, "create_connection", return_value=client):
            connection = headless.Devtools("ws://127.0.0.1/devtools/test")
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
        with mock.patch.object(headless.queue, "Queue", return_value=box):
            with self.assertRaisesRegex(RuntimeError, "Runtime.evaluate never answered"):
                connection.call("Runtime.evaluate")
        box.get.assert_called_once_with(timeout=60)
        self.assertFalse(connection.answers)
        self.assertTrue(connection.alive)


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
        "import subprocess, sys, time; sys.path.insert(0, sys.argv[1]); import headless; "
        "child = subprocess.Popen(['sleep', '300']); dog = headless.tether(child); "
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
        dog = subprocess.Popen(["/bin/sh", "-c", headless._WATCH, "tether", "999999", str(child.pid), "nothing-of-that-name"],
                               start_new_session=True)
        dog.wait(timeout=10)
        self.assertTrue(alive(child.pid))


@unittest.skipIf(sys.platform == "win32", "the stand-in browsers are shell scripts")
class StartTests(unittest.TestCase):
    """A browser that offers no page is said to have offered none, with why:
    `Chrome never offered a debuggable page` alone was once the whole
    diagnosis of a check that failed now and then on a hosted runner."""

    def stand_in(self, script: str) -> str:
        """A program to start in Chrome's place."""
        folder = pathlib.Path(tempfile.mkdtemp(prefix="civvis-stand-in-"))
        self.addCleanup(shutil.rmtree, folder, ignore_errors=True)
        program = folder / "browser"
        program.write_text(f"#!/bin/sh\n{script}\n", encoding="utf-8")
        program.chmod(0o755)
        return str(program)

    def refused(self, script: str) -> str:
        """What is said of a browser that offers no page, which leaves no
        profile behind."""
        browser = self.stand_in(script)
        profile = pathlib.Path(browser).with_name("profile")
        profile.mkdir()
        with mock.patch.object(headless, "fresh_profile", return_value=str(profile)), \
                self.assertRaises(RuntimeError) as raised:
            headless.Chrome("stand-in", binary=browser)
        self.assertFalse(profile.exists())
        return str(raised.exception)

    def test_one_that_ends_is_not_waited_for_and_its_words_are_passed_on(self):
        started = time.monotonic()
        said = self.refused("echo 'cannot open shared object file' >&2; exit 7")
        self.assertIn("it ended with status 7", said)
        self.assertIn("cannot open shared object file", said)
        self.assertLess(time.monotonic() - started, headless.READY_SECONDS / 2)

    def test_one_that_never_answers_is_given_up_and_ended(self):
        with mock.patch.object(headless, "READY_SECONDS", 0.5):
            said = self.refused("exec sleep 300")
        self.assertIn("Chrome never offered a page to drive", said)
        self.assertIn("Chrome wrote nothing to stderr", said)

    def test_the_tail_of_what_it_said_is_bounded(self):
        log = pathlib.Path(self.stand_in("")).with_name("said.log")
        self.assertIn("could not be read", headless.stderr_tail(log))
        log.write_text("\n".join(f"line {n}" for n in range(20)), encoding="utf-8")
        tail = headless.stderr_tail(log, lines=3)
        self.assertIn("line 17\nline 18\nline 19", tail)
        self.assertNotIn("line 16", tail)

    def test_the_page_is_the_one_at_the_address_asked_for(self):
        def target(url: str, kind: str = "page", **more) -> dict:
            return {"type": kind, "url": url, "webSocketDebuggerUrl": "ws://of/" + url, **more}

        blank, worker = target("about:blank"), target("http://127.0.0.1:81/worker.js", "worker")
        there = target("http://127.0.0.1:81/elsewhere?seed=4")
        self.assertIs(headless.page_at([worker, blank, there], "http://127.0.0.1:81/?slow=1"), there)
        self.assertIsNone(headless.page_at([worker, blank], "http://127.0.0.1:81/"), "it has not left the blank page yet")
        self.assertIsNone(headless.page_at([target("http://127.0.0.1:811/")], "http://127.0.0.1:81/"), "another port")
        self.assertIs(headless.page_at([worker, blank], "about:blank"), blank)
        self.assertIsNone(headless.page_at([{"type": "page", "url": "about:blank"}], "about:blank"), "it cannot be driven")


if __name__ == "__main__":
    unittest.main()
