"""A CPU guard protects real Terminal ladder work without trusting an old intent."""

from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from ops import civvis_terminal_handoff as handoff


ROOT = " 21185 52992 S /bin/zsh /repo/tools/ops/civvis-game-supervisor.sh\n"
CHILD = " 84860 21185 S /bin/zsh /repo/tools/ops/civvis-game-supervisor.sh\n"
COFFEE = " 21188 21185 S /usr/bin/caffeinate -dims /bin/zsh /repo/tools/ops/civvis-game-supervisor.sh\n"
BUILD = " 26367 84860 S /tools/cargo build --release --bin civvis_orders --bin civvis\n"
CLIMB = " 84862 21185 S /Version/Resources/Python.app/Contents/MacOS/Python -u tools/civ6_civvis_climb.py --attempts 1\n"


def phase(*rows):
    return handoff.terminal_handoff_phase(21185, handoff.parse_processes("".join(rows)))


class TerminalHandoffTest(unittest.TestCase):
    def test_the_owned_release_prebuild_covers_a_no_civ_window(self):
        self.assertEqual(phase(ROOT, COFFEE, CHILD, BUILD), "build")

    def test_actual_setup_also_covered_before_the_game_exists(self):
        self.assertEqual(phase(ROOT, COFFEE, CLIMB), "setup")

    def test_idle_supervisor_or_a_strangers_build_does_not_hold_batch_work(self):
        self.assertIsNone(phase(ROOT, COFFEE, CHILD, BUILD.replace("84860", "9001")))
        self.assertIsNone(phase(ROOT, COFFEE, CHILD, BUILD.replace("--bin civvis_orders ", "")))

    def test_stale_reused_owner_and_zombies_fail_closed(self):
        self.assertIsNone(phase(CHILD, BUILD))
        self.assertIsNone(phase(ROOT.replace("/bin/zsh", "/usr/bin/grep"), CHILD, BUILD))
        self.assertIsNone(phase(ROOT.replace(" S ", " Z "), CHILD, BUILD))
        self.assertIsNone(phase(ROOT, CHILD, BUILD.replace(" S ", " T ")))

    def test_shell_or_python_inline_commands_are_not_the_native_lane(self):
        self.assertIsNone(phase(ROOT.replace("/bin/zsh ", "/bin/zsh -c "), CHILD, BUILD))
        self.assertIsNone(phase(ROOT, CLIMB.replace("Python -u ", "Python -c ")))

    def test_live_query_requires_current_intent_and_tolerates_ps_failure(self):
        with tempfile.TemporaryDirectory() as temp:
            intent, owner = Path(temp) / "intent", Path(temp) / "owner"
            intent.write_text("paused\n")
            owner.write_text("21185\n")
            with patch.object(handoff.subprocess, "run") as ps:
                self.assertIsNone(handoff.current_phase(intent, owner))
                ps.assert_not_called()
                intent.write_text("terminal\n")
                ps.return_value.stdout = ROOT + CHILD + BUILD
                self.assertEqual(handoff.current_phase(intent, owner), "build")
                ps.side_effect = subprocess.TimeoutExpired("ps", 1.5)
                self.assertIsNone(handoff.current_phase(intent, owner))
                owner.write_text("-1\n")
                self.assertIsNone(handoff.current_phase(intent, owner))
                self.assertEqual(ps.call_count, 2)

    def test_installer_preserves_existing_checks_and_can_run_twice(self):
        with tempfile.TemporaryDirectory() as temp:
            guard = Path(temp) / "civvis-cpu-headroom"
            original = '#!/bin/zsh\nlane_live() {\n  [[ -e $OFF_SWITCH ]] && return 1\n' + handoff.LEGACY_GATE + "\n"
            guard.write_text(original)
            guard.chmod(0o751)
            self.assertTrue(handoff.install_guard_probe(guard, b"test probe bytes"))
            self.assertFalse(handoff.install_guard_probe(guard, b"test probe bytes"))
            self.assertEqual(guard.with_name(guard.name + ".before-terminal-handoff").read_text(), original)
            self.assertEqual(guard.stat().st_mode & 0o777, 0o751)
            self.assertIn("[[ -e $OFF_SWITCH ]] && return 1", guard.read_text())
            self.assertIn(handoff.TERMINAL_GATE, guard.read_text())
            self.assertEqual(guard.with_name("civvis-terminal-handoff").read_bytes(), b"test probe bytes")

    def test_an_unrecognized_guard_is_left_unchanged(self):
        with tempfile.TemporaryDirectory() as temp:
            guard = Path(temp) / "civvis-cpu-headroom"
            guard.write_text("do not replace\n")
            with self.assertRaisesRegex(ValueError, "different lane check"):
                handoff.install_guard_probe(guard, b"test probe bytes")
            self.assertEqual(list(guard.parent.iterdir()), [guard])


if __name__ == "__main__":
    unittest.main()
