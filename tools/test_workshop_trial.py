"""Exercise the local proof harness without starting the game or writing to Steam."""
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_trial as w  # noqa: E402


class TrialTests(unittest.TestCase):
    def setUp(self):
        self.root = self.enterContext(tempfile.TemporaryDirectory(prefix="game test "))
        self.root = Path(self.root)
        self.enterContext(patch.object(w.lab, "LAB", self.root))
        self.trial = w.Trial(self.root / "stage", "MAPSIZE_DUEL", "site", w.RULESETS[0], 1)

    def test_simulated_player_never_follows_a_borrowed_seat(self):
        source = Path(__file__).resolve().parent / "civ6_control/mod/CivvisControlAgent.lua"
        target = self.root / "Agent.lua"
        target.write_bytes(source.read_bytes())
        w.gate_human(self.root, 3)
        text = target.read_text(encoding="utf-8")
        self.assertIn("rivals = true", text)
        self.assertIn("Game.GetLocalPlayer()==0 and (Game.GetCurrentGameTurn() or 0)<=3", text)
        with self.assertRaisesRegex(RuntimeError, "isolate"):
            w.gate_human(self.root, 3)
        target.write_bytes(source.read_bytes())
        (self.root / "Another.lua").write_bytes(source.read_bytes())
        with self.assertRaisesRegex(RuntimeError, "isolate"):
            w.gate_human(self.root, 3)
        self.assertEqual(target.read_bytes(), source.read_bytes())

    def test_expected_seats_include_the_last_player_and_respect_split(self):
        self.assertEqual(w.seats("MAPSIZE_DUEL", "siege"), [1])
        self.assertEqual(w.seats("MAPSIZE_TINY", "split"), [1, 3])
        self.assertEqual(w.seats("MAPSIZE_HUGE", "site"), list(range(1, 12)))

    def test_only_one_item_is_hidden_only_for_the_trial(self):
        item = self.root / w.rivals.PUBLIC_ITEM
        with patch.object(w, "available"), patch.object(w.lab.env, "macos_workshop_dir", return_value=self.root), \
                patch.object(w.lab, "program", return_value=self.root / "Civ6"):
            normal = w.lab.Game(1, self.root, None, 1)
            self.assertEqual(self.trial.launch_command(), normal.launch_command())
            item.mkdir()
            (item / "do-not-touch").write_bytes(b"ok")
            cmd = self.trial.launch_command()
            self.assertEqual(cmd[0], "/usr/bin/sandbox-exec")
            self.assertIn(f"ITEM={item.resolve()}", cmd)
            self.assertIn("deny file-read*", cmd[-2])
            self.assertEqual(normal.launch_command(), [cmd[-1]])
            self.assertEqual((item / "do-not-touch").read_bytes(), b"ok")

    def test_stops_on_other_games_halt_or_recent_keyboard_input(self):
        with patch.object(w.gamelock, "operator_halt_description", return_value="operator halt"), \
                patch.object(w.lab, "seat_taken") as check:
            with self.assertRaisesRegex(RuntimeError, "operator halt"):
                w.available()
            check.assert_not_called()
        with patch.object(w.gamelock, "operator_halt_description", return_value=None), \
                patch.object(w.lab, "seat_taken", return_value="another game") as check, \
                patch.object(w.operator_presence, "hid_idle_seconds", return_value=0):
            with self.assertRaisesRegex(RuntimeError, "another game"):
                w.available()
            check.return_value = None
            with self.assertRaisesRegex(RuntimeError, "desktop"):
                w.available()

    def test_failure_releases_the_lock_and_removes_only_the_private_home(self):
        key = w.lab.SEAT
        with patch.object(w.lab, "leave_seat") as leave, self.assertRaisesRegex(RuntimeError, "failed"), w.profile():
            private = w.lab.LAB
            self.assertNotEqual(private, self.root)
            raise RuntimeError("failed")
        leave.assert_called_once_with()
        self.assertFalse(private.exists())
        self.assertEqual(w.lab.LAB, self.root)
        self.assertEqual(w.lab.SEAT, key)
        self.assertTrue(self.root.is_dir())

    def test_turns_after_the_opening_must_match_the_draw_in_the_save(self):
        log = self.root / "Automation.log"
        hand = "1=jack,2=siege"
        for first in (1, 2):
            lines = [f"CIVVISLAB draw {t} {hand} {hand}" for t in (2, 3)]
            log.write_text("\n".join(lines + lines[-1:]))
            self.assertEqual(w.draw(log, first, 3, [1, 2]), hand)
            for bad in (lines[0], lines[1], lines[0].replace(hand, "1=jack") + "\n" + lines[1],
                        "\n".join(lines).replace(hand, hand + ",corrupt"),
                        lines[0] + "\n" + lines[1].replace("jack", "holy"),
                        lines[0] + "\n" + lines[1].replace("jack", "holy", 1)):
                log.write_text(bad)
                with self.assertRaises(ValueError):
                    w.draw(log, first, 3, [1, 2])

    def test_stopped_or_early_games_cannot_produce_a_report(self):
        with patch.object(self.trial, "play", return_value="broken off"), \
                patch.object(self.trial, "stop") as stop, patch.object(self.trial, "report") as report:
            with self.assertRaisesRegex(RuntimeError, "incomplete trial"):
                self.trial.exercise()
            stop.assert_called_once_with()
            report.assert_not_called()

    def test_a_module_without_the_test_controller_path_is_insufficient(self):
        t = self.trial
        t.out.mkdir()
        log = t.out / "Modding.log"
        log.write_text("Applying Component - CivvisPlanner (ImportFiles)\n")
        with self.assertRaisesRegex(ValueError, "did not register"):
            t.report()
        script = (t.root / w.lab.DOCUMENTS / "Mods/CivvisRivals/CivvisSolo.lua").resolve()
        with log.open("a") as f:
            f.write(f"GameplayScripts - Registering {script}\n")
        events = t.out / "events.jsonl"
        events.write_text('{"kind":"seat","local_player":0,"ruleset":"RULESET_EXPANSION_2"}\n')
        result = dict(first=1, last=1, reported_applied=1)
        with patch.object(w.workshop_game, "verify", return_value=result), \
                patch.object(w, "_resolved_setup", return_value=("site", None)) as setup:
            self.assertEqual(t.report()["lineup"], "site")
            for key in result:
                result[key] = 0
                with self.assertRaisesRegex(ValueError, "incomplete"):
                    t.report()
                result[key] = 1
            setup.return_value = ("mixed", None)
            with self.assertRaisesRegex(ValueError, "ruleset"):
                t.report()


if __name__ == "__main__":
    unittest.main()
