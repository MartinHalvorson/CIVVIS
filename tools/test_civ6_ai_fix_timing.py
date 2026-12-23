#!/usr/bin/env python3
"""Native priority durations and the boundary between two completed AI fix runs."""

import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_ai_fix_timing as timing  # noqa: E402

STEAM = "1234567890ab"
TRIAL = "cdef12345678"


class Readback(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        self.runs = root / "runs"
        self.folder = root / "archives" / "game"
        self.folder.mkdir(parents=True)
        self.events = self.runs / self.folder.name / "events.jsonl"
        self.events.parent.mkdir(parents=True)
        self.stats = self.folder / "Player_Stats.csv"
        self.native = self.folder / "AI_Victories.csv"
        self.example()

    def example(self):
        self.seat = dict(kind="seat", players=6, speed="GAMESPEED_ONLINE", ruleset="RULESET_EXPANSION_2")
        self.auto = dict(kind="autoplay", started=True, ai_fix_seats="1", ai_fix_build=STEAM)
        self.turns = []
        self.log = ["Game Turn, Player, Strategy, Status",
                    "1, 0, STRATEGY_EARLY_EXPLORATION, Following",
                    "1, 1, CIVVIS_STAGE, Following",
                    "2, 1, CIVVIS_GUARD, Following",
                    "6, 1, CIVVIS_EXPAND, Following",
                    "22, 1, CIVVIS_GUARD, Stopped",
                    "42, 1, CIVVIS_GUARD, Following",
                    "49, 3, STRATEGY_EARLY_EXPLORATION, Stopped"]
        self.board = ["Game Turn, Player, Num Cities"]
        for turn in range(1, 51):
            majors = [dict(team=i, player=i, civ=f"CIVILIZATION_{i}") for i in range(6)]
            if turn > 1:
                # Reading T+1 sees the guard decision taken by the rival at T.
                # An alert at T2, then T24 to T42. Only T42 can reactivate.
                until = 4 if turn == 3 else 84 if 25 <= turn <= 43 else 0
                majors[1]["fix"] = f"tourist|tourist|0|{until}"
            self.turns.append(dict(kind="turn", self_play=True, turn=turn, majors=majors))
            self.board.extend(f"{turn}, {m['civ']}, 1" for m in majors)
        self.end = dict(kind="victory", turn=50, team=1, victory_type="VICTORY_CULTURE")
        self.save()

    def save(self):
        data = [self.seat, self.auto, *self.turns, self.end]
        self.events.write_text("".join(json.dumps({"run": "game", **r}) + "\n" for r in data), encoding="utf-8")
        self.stats.write_text("\n".join(self.board) + "\n", encoding="utf-8-sig")
        self.native.write_text("\n".join(self.log) + "\n", encoding="utf-8")

    def inspect(self):
        return timing.report([self.folder], self.runs)

    def test_on_and_off_are_two_intervals_and_the_open_tail_is_neither(self):
        actual = self.inspect()[STEAM]
        self.assertEqual(actual["model_hold_turns"], 20)
        self.assertEqual(actual["completed"], {"count": 1, "minimum": 20, "at_20": 1})
        self.assertEqual(actual["reactivations"], actual["completed"])
        self.assertEqual(actual["open_at_end"], 3)
        self.assertEqual(actual["seat_turns"], 49)
        self.assertEqual(actual["guard_requested"], 20)
        self.assertEqual(actual["guard_missing"], 18)
        self.assertEqual(actual["guard_outside_request"], 19 + 7)
        self.assertEqual(actual["guard_model_mismatches"], 0)
        self.assertEqual(actual["guard_and_expand"], 16 + 8)
        self.assertEqual(actual["over_two"], 16 + 8)
        self.assertEqual(actual["inferred_from_memory"], 49)
        self.assertEqual(actual["reported_support"], {})

    def test_early_native_stop_is_evidence_against_the_model(self):
        self.log[5] = "7, 1, CIVVIS_GUARD, Stopped"
        self.save()
        actual = self.inspect()[STEAM]
        self.assertEqual(actual["completed"], {"count": 1, "minimum": 5, "at_20": 0})
        self.assertEqual(actual["reactivations"]["minimum"], 35)
        self.assertEqual(actual["guard_model_mismatches"], 15)

    def test_exact_support_overrides_the_memory_in_a_two_build_game(self):
        self.auto.update(ai_fix_trial=True, ai_fix_build=TRIAL, ai_fix_rest="2", ai_fix_rest_build=STEAM)
        self.log = [r.replace("CIVVIS_", "CIVTRY_") for r in self.log]
        self.log.insert(2, "1, 2, CIVVIS_CAMPUS, Following")
        for t in self.turns[1:]:
            t["majors"][1]["fix_job"] = "STAGE/EXPAND"
            t["majors"][2].update(fix_rest="moonshot|moonshot|0|0", fix_rest_job="CAMPUS/GUARD")
        self.save()
        data = self.inspect()
        self.assertEqual(set(data), {STEAM, TRIAL})
        self.assertEqual(data[TRIAL]["guard_requested"], 0)
        self.assertEqual(data[TRIAL]["reported_support"]["EXPAND"], {"requests": 49, "missing": 5})
        self.assertEqual(data[STEAM]["explicit_jobs"], 49)
        self.assertEqual(data[STEAM]["guard_missing"], 49)
        self.assertIsNone(data[STEAM]["completed"]["minimum"])
        self.assertEqual(data[STEAM]["reported_support"]["GUARD"], {"requests": 49, "missing": 49})

    def test_trial_additions_are_counted_without_treating_a_screen_as_a_trial(self):
        self.auto.update(ai_fix_trial=True, ai_fix_build=TRIAL)
        self.log = [s.replace("CIVVIS_", "CIVTRY_") for s in self.log]
        self.log.insert(2, "1, 1, CIVTRY_TRIAL_OPENING, Following")
        self.log.insert(6, "20, 1, CIVTRY_TRIAL_OPENING, Stopped")
        self.turns[2]["majors"][1]["fix_job"] = "STAGE/TRIAL_OPENING"
        self.save()
        row = self.inspect()[TRIAL]
        self.assertEqual(row["new_trial_priorities"], ["TRIAL_OPENING"])
        self.assertEqual(row["active_turns"]["TRIAL_OPENING"], 19)
        self.assertEqual(row["active_turns"]["GUARD"], 28)
        self.assertEqual(row["reported_support"]["TRIAL_OPENING"], {"requests": 1, "missing": 0})
        for bad in ("LEVER_A", "stray!", ""):
            self.log[2] = f"1, 1, CIVTRY_{bad}, Following"
            self.save()
            with self.assertRaisesRegex(ValueError, "unexpected strategy"):
                self.inspect()

    def test_no_projection_after_the_last_evidence_or_elimination(self):
        self.log.pop()
        self.save()
        self.assertEqual(self.inspect()[STEAM]["seat_turns"], 42)
        self.log.append("49, 3, STRATEGY_RAPID_EXPANSION, Following")
        for row in self.turns[45:]:
            row["majors"].pop(1)
        self.end["team"] = 2
        self.save()
        self.assertEqual(self.inspect()[STEAM]["seat_turns"], 44)

    def test_another_run_with_the_same_build_adds_samples_once(self):
        other = self.folder.with_name("second")
        other.mkdir()
        for path in (self.stats, self.native):
            (other / path.name).write_bytes(path.read_bytes())
        (self.runs / other.name).mkdir()
        second = self.events.read_text(encoding="utf-8").replace('"game"', '"second"')
        (self.runs / other.name / self.events.name).write_text(second, encoding="utf-8")
        actual = timing.report([other, self.folder], self.runs)[STEAM]
        self.assertEqual(actual["games"], 2)
        self.assertEqual(actual["seat_turns"], 98)
        self.assertEqual(actual["completed"], {"count": 2, "minimum": 20, "at_20": 2})

    def test_events_must_be_one_complete_matching_game(self):
        for what, change in [
            ("another game", lambda: self.seat.update(run="different")),
            ("Online", lambda: self.seat.update(speed="GAMESPEED_STANDARD")),
            ("recorded winner", lambda: self.end.update(kind="unfinished")),
            ("consecutive", lambda: self.turns[9].update(turn=9)),
            ("multiple recorded victories", lambda: self.turns.append(self.end)),
            ("multiple seated", lambda: self.turns.append(self.seat)),
            ("invalid major", lambda: self.turns[9]["majors"][2].update(player=1)),
            ("memory", lambda: self.turns[9]["majors"][1].update(fix="invalid")),
            ("unknown requested", lambda: self.turns[9]["majors"][1].update(fix_job="STAGE/UNKNOWN")),
            ("wrong seat", lambda: self.auto.update(ai_fix_trial=True)),
            ("overlapping deals", lambda: self.auto.update(ai_fix_seats="1,1")),
            ("build stamp", lambda: self.auto.update(ai_fix_build="unknown")),
            ("not dealt", lambda: self.turns[4]["majors"][2].update(fix="tourist|tourist|0|0")),
        ]:
            with self.subTest(what):
                self.example()
                change()
                self.save()
                with self.assertRaisesRegex(ValueError, what):
                    self.inspect()

    def test_unrelated_native_folders_and_malformed_rows_are_rejected(self):
        def wrong_start():
            self.board[1] = "1, CIVILIZATION_ANOTHER, 1"

        def short_stats():
            del self.board[-18:]

        for what, change in [
            ("civilizations", wrong_start),
            ("end turns", short_stats),
            ("incomplete", lambda: self.log.append("50, 1, CIVVIS_GUARD")),
            ("goes back", lambda: self.log.append("48, 1, CIVVIS_EXPAND, Stopped")),
            ("wrong seat", lambda: self.log.append("49, 0, CIVVIS_CAMPUS, Following")),
            ("unexpected strategy", lambda: self.log.append("49, 1, CIVVIS_BOGUS, Following")),
            ("unpaired", lambda: self.log.append("49, 1, CIVVIS_STAGE, Following")),
            ("unpaired", lambda: self.log.append("49, 1, CIVVIS_TRADE, Stopped")),
            ("no opening", lambda: self.log.pop(2)),
        ]:
            with self.subTest(what):
                self.example()
                change()
                self.save()
                with self.assertRaisesRegex(ValueError, what):
                    self.inspect()

    def test_command_is_read_only_and_rejects_double_counting(self):
        paths = self.events, self.stats, self.native
        before = [p.read_bytes() for p in paths]
        args = ["--runs", self.runs.as_posix(), self.folder.as_posix()]
        with redirect_stdout(io.StringIO()) as txt:
            timing.main(args)
            self.assertIn("GUARD model mismatches 0", txt.getvalue())
        with redirect_stdout(io.StringIO()) as txt:
            timing.main(["--json", *args])
            self.assertEqual(json.loads(txt.getvalue()), self.inspect())
        with redirect_stderr(io.StringIO()) as err, self.assertRaises(SystemExit):
            timing.main(args + [args[-1]])
        self.assertIn("same run", err.getvalue())
        self.assertEqual([p.read_bytes() for p in paths], before)


if __name__ == "__main__":
    unittest.main()
