#!/usr/bin/env python3
"""Exercise Terminal reload intent against isolated mock owner processes."""

import os
from pathlib import Path
import signal
import subprocess
import sys
from tempfile import TemporaryDirectory
import time
import unittest


HELPER = Path(__file__).resolve().parent / 'ops/civvis-supervisor-safe-reload.sh'
ZSH = '/bin/zsh'


@unittest.skipUnless(Path(ZSH).exists() and hasattr(os, 'killpg'), 'needs zsh and process groups')
class TerminalSafeReload(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.intent = self.root / 'intent'
        self.intent.write_text('terminal\n')
        self.owner_dir = self.root / 'host.lock'
        self.owner_dir.mkdir()
        self.supervisor_dir = self.root / 'supervisor.lock'
        self.supervisor_dir.mkdir()
        self.host = self.root / 'civvis-interactive-host.sh'
        self.supervisor = self.root / 'civvis-game-supervisor.sh'
        self.log = self.root / 'reload.log'
        self.env = os.environ | {
            'CIVVIS_SUPERVISOR': str(self.supervisor),
            'CIVVIS_SUPERVISOR_LOCK': str(self.supervisor_dir),
            'CIVVIS_INTERACTIVE_HOST': str(self.host),
            'CIVVIS_INTERACTIVE_HOST_LOCK': str(self.owner_dir),
            'CIVVIS_GAME_HOLDER': str(self.root / 'not-running.json'),
            'CIVVIS_SUPERVISOR_RELOAD_LOCK': str(self.root / 'reload.lock'),
            'CIVVIS_SUPERVISOR_RELOAD_LOG': str(self.log),
            'CIVVIS_SUPERVISOR_RELOAD_POLL_S': '0.1',
            'CIVVIS_OPERATOR_INTENT_FILE': str(self.intent),
        }
        self.host.write_text('''print -r -- "$$" > "$CIVVIS_INTERACTIVE_HOST_LOCK/pid"
trap 'exit 0' TERM HUP INT
while true; do /bin/zsh "$CIVVIS_SUPERVISOR"; done
''')
        self.supervisor.write_text('''print -r -- "$$" > "$CIVVIS_SUPERVISOR_LOCK/pid"
trap 'exit 0' TERM HUP INT
while true; do sleep 0.1; done
''')
        self.host_process = subprocess.Popen([ZSH, str(self.host)], env=self.env, start_new_session=True,
                                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.addCleanup(self.stop_mock_tree)
        until = time.monotonic() + 5
        while not (self.supervisor_dir / 'pid').exists():
            self.assertLess(time.monotonic(), until, 'the mock supervisor did not start')
            time.sleep(0.05)
        self.first_pid = self.read_pid()

    def stop_mock_tree(self):
        try:
            os.killpg(self.host_process.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        try:
            self.host_process.wait(timeout=3)
        except subprocess.TimeoutExpired:
            os.killpg(self.host_process.pid, signal.SIGKILL)
            self.host_process.wait(timeout=3)

    def read_pid(self):
        return int((self.supervisor_dir / 'pid').read_text())

    def invoke(self, *args):
        return subprocess.run([ZSH, str(HELPER), *args], env=self.env, capture_output=True, text=True, timeout=12)

    def test_ordinary_reload_does_not_take_over_terminal_intent(self):
        result = self.invoke()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.read_pid(), self.first_pid)
        self.assertIn('no supervisor reload requested', self.log.read_text())

    def test_terminal_reload_will_not_touch_an_unowned_supervisor(self):
        (self.owner_dir / 'pid').write_text(f'{os.getpid()}\n')
        result = self.invoke('--terminal-owner')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.read_pid(), self.first_pid)
        self.assertIn('no verified Terminal owner', self.log.read_text())

    def test_terminal_owner_restarts_its_own_idle_supervisor(self):
        result = self.invoke('--terminal-owner')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotEqual(self.read_pid(), self.first_pid)
        self.assertIn(f'replacement supervisor {self.read_pid()} confirmed', self.log.read_text())
        self.assertEqual(self.intent.read_text(), 'terminal\n')

    def test_terminal_request_respects_a_stopped_intent(self):
        self.intent.write_text('stopped\n')
        result = self.invoke('--terminal-owner')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.read_pid(), self.first_pid)
        self.assertIn('no supervisor reload requested', self.log.read_text())

    def test_cancelled_wait_releases_the_frozen_supervisor(self):
        def state():
            return subprocess.check_output(['ps', '-p', str(self.first_pid), '-o', 'stat='], text=True).strip()

        with subprocess.Popen([ZSH, str(HELPER), '--terminal-owner'], env=self.env,
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as helper:
            until = time.monotonic() + 5
            try:
                while not state().startswith('T'):
                    self.assertLess(time.monotonic(), until, 'the helper did not freeze the mock supervisor')
                    time.sleep(0.01)
            finally:
                helper.terminate()
                helper.wait(timeout=5)
        self.assertEqual(self.read_pid(), self.first_pid)
        self.assertFalse(state().startswith('T'), 'the stopped process must be resumed on cancellation')

    def test_terminal_owner_does_not_reload_an_active_game(self):
        native = self.root / 'civ6_play.py'
        native.write_text('import time\ntime.sleep(30)\n')
        with subprocess.Popen([sys.executable, str(native)]) as game:
            try:
                Path(self.env['CIVVIS_GAME_HOLDER']).write_text(f'{{\n  "pid": {game.pid}\n}}\n')
                with subprocess.Popen([ZSH, str(HELPER), '--terminal-owner'], env=self.env,
                                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as helper:
                    try:
                        time.sleep(1.3)
                        self.assertIsNone(helper.poll())
                        self.assertEqual(self.read_pid(), self.first_pid)
                        self.assertNotIn('verified idle gap', self.log.read_text())
                    finally:
                        helper.terminate()
                        helper.wait(timeout=5)
            finally:
                game.terminate()
                game.wait(timeout=5)


if __name__ == '__main__':
    unittest.main()
