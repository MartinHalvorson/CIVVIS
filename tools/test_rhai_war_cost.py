"""The war-cost reader counts what a live war took and reads the same lines off simulated rows."""

from __future__ import annotations

import contextlib
import gzip
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import rhai_war_cost as cost  # noqa: E402


def _summary(**changes) -> dict:
    body = {"difficulty": "DIFFICULTY_DEITY", "rival_mods": ["rhai-5"],
            "seat": {"players": 6, "size": "MAPSIZE_SMALL"}, "last_turn": 60,
            "outcome": {"kind": "defeat"}}
    body.update(changes)
    return body


def _state(turn: int, *, cities=((10, 10),), at_war=(), military=100) -> dict:
    """Our cities by plot (their ids count from 1) and two major rivals, players 1 and 2."""
    return {"kind": "state", "turn": turn, "military": military,
            "cities": [{"id": i + 1, "x": x, "y": y} for i, (x, y) in enumerate(cities)],
            "rivals": [{"player": player, "at_war": player in at_war, "military": 400}
                       for player in (1, 2)]}


def _blow(turn: int, *, by=1, kind="UNIT_SWORDSMAN", at=(10, 10), health=(200, 150),
          walls=(0, 0)) -> dict:
    return {"kind": "combat", "turn": turn, "against_us": True,
            "attacker": {"type": "unit", "player": by, "kind": kind},
            "defender": {"type": "district", "x": at[0], "y": at[1], "hp": health[0],
                         "wall_hp": walls[0]},
            "defender_hp_end": health[1], "defender_wall_hp_end": walls[1]}


def _kill(turn: int, *, by=1) -> dict:
    return {"kind": "combat", "turn": turn, "against_us": True, "defender_killed": True,
            "attacker": {"type": "unit", "player": by, "kind": "UNIT_WARRIOR"},
            "defender": {"type": "unit", "x": 9, "y": 9, "hp": 40}}


def _lost(turn: int, city: int, *, at_war=True) -> dict:
    return {"kind": "city_lost", "turn": turn, "city": city, "at_war_when_held": at_war}


def _write(root: Path, tag: str, summary: dict, events: list[dict], *, gz=False) -> None:
    run = root / "runs" / tag
    run.mkdir(parents=True)
    (run / "summary.json").write_text(json.dumps(summary))
    text = "".join(json.dumps(event) + "\n" for event in events)
    if gz:
        with gzip.open(run / "events.jsonl.gz", "wt") as handle:
            handle.write(text)
    else:
        (run / "events.jsonl").write_text(text)


def _peace(first: int, last: int, **state) -> list[dict]:
    return [_state(turn, **state) for turn in range(first, last + 1)]


class LiveGames(unittest.TestCase):
    def _root(self) -> Path:
        self._dir = tempfile.TemporaryDirectory()
        self.addCleanup(self._dir.cleanup)
        return Path(self._dir.name)

    def test_only_whole_six_player_deity_games_against_the_mod_are_read(self):
        root = self._root()
        whole = _peace(1, 45)
        _write(root, "civvis-t1-20261220T010101Z", _summary(), whole)
        _write(root, "civvis-t1-20261220T020202Z", _summary(rival_mods=["rhai"]), whole)
        _write(root, "civvis-t1-20261220T030303Z", _summary(difficulty="DIFFICULTY_KING"), whole)
        _write(root, "civvis-t1-20261220T040404Z", _summary(), _peace(20, 80))   # joined late
        _write(root, "civvis-t1-20261220T050505Z", _summary(), _peace(1, 30))    # too short
        self.assertEqual([g["tag"] for g in cost.games(root)], ["civvis-t1-20261220T010101Z"])

    def test_since_keeps_the_games_of_that_day_on(self):
        root = self._root()
        _write(root, "civvis-t1-20261220T010101Z", _summary(), _peace(1, 45))
        _write(root, "civvis-t1-20261224T010101Z", _summary(), _peace(1, 45), gz=True)
        self.assertEqual(len(cost.games(root)), 2)
        self.assertEqual([g["tag"] for g in cost.games(root, "2026-12-23")],
                         ["civvis-t1-20261224T010101Z"])

    def test_a_blow_counts_on_a_city_centre_and_from_a_major(self):
        root = self._root()
        events = _peace(1, 45, cities=((10, 10), (20, 20)))
        events += [
            _blow(30),                                  # a major on a centre: counts
            _blow(30, kind="UNIT_GALLEY"),              # and so does its ship
            _blow(31, at=(11, 10)),                     # an encampment beside the centre
            _blow(31, by=40),                           # a city-state
            _blow(32, by=63),                           # a barbarian
            _kill(33), _kill(33, by=63),
        ]
        _write(root, "civvis-t1-20261220T010101Z", _summary(), events)
        game = cost.games(root)[0]
        self.assertEqual([(b["turn"], b["ship"], b["city"]) for b in game["blows"]],
                         [(30, False, 1), (30, True, 1)])
        self.assertEqual(game["killed"], [33])
        self.assertEqual(game["blows"][0]["health"], 50)
        self.assertIs(game["blows"][0]["walled"], False)

    def test_a_blow_without_the_health_reading_is_counted_and_not_measured(self):
        root = self._root()
        unread = _blow(30)
        del unread["defender"]["hp"], unread["defender_hp_end"]
        _write(root, "civvis-t1-20261220T010101Z", _summary(), _peace(1, 45) + [unread])
        blow = cost.games(root)[0]["blows"][0]
        self.assertIsNone(blow["health"])
        self.assertIsNone(blow["walled"])

    def test_the_first_war_reads_the_turns_after_it(self):
        root = self._root()
        two = ((10, 10), (20, 20))
        events = _peace(1, 39, cities=two)
        events += [_state(40, cities=two, at_war=(1,))]
        events += [_state(turn, cities=two, at_war=(1,)) for turn in range(41, 46)]
        events += [_lost(46, 2)]
        events += [_state(turn, cities=two[:1], at_war=(1,)) for turn in range(46, 90)]
        events += [_kill(45), _kill(50), _kill(75)]      # the last is past 30 turns
        _write(root, "civvis-t1-20261220T010101Z", _summary(), events)
        record = cost.first_war(cost.games(root)[0])
        self.assertEqual((record["turn"], record["cities"], record["power"]), (40, 2, 4.0))
        self.assertTrue(record["fewer_10"] and record["lost_10"])
        self.assertTrue(record["fewer_30"] and record["lost_30"])
        self.assertIs(record["dead_40"], False)
        self.assertEqual(record["units_lost_30"], 2)

    def test_a_dead_seat_has_lost_and_a_log_that_stops_is_not_read(self):
        root = self._root()
        war = _peace(1, 39) + [_state(turn, at_war=(2,)) for turn in range(40, 48)]
        _write(root, "civvis-t1-20261220T010101Z", _summary(),
               war + [{"kind": "defeat", "turn": 47, "ours": True},
                      {"kind": "defeat", "turn": 30, "ours": False}])
        _write(root, "civvis-t1-20261221T010101Z", _summary(outcome=None), list(war))
        dead, stopped = (cost.first_war(game) for game in cost.games(root))
        self.assertTrue(dead["fewer_10"] and dead["lost_10"] and dead["dead_40"])
        self.assertEqual(dead["units_lost_30"], 0)
        self.assertIsNone(stopped["fewer_10"])
        self.assertIsNone(stopped["dead_40"])
        self.assertIsNone(stopped["units_lost_30"])

    def test_no_war_no_record(self):
        root = self._root()
        _write(root, "civvis-t1-20261220T010101Z", _summary(), _peace(1, 45))
        self.assertIsNone(cost.first_war(cost.games(root)[0]))

    def test_sieges_are_cut_at_the_gap_and_know_whether_the_city_fell(self):
        game = {"blows": [{"turn": t, "city": 1} for t in (30, 31, 34, 40, 41)]
                + [{"turn": 50, "city": 2}],
                "lost": [(43, 1, True), (52, 2, False)]}
        laid = sorted(cost.sieges(game), key=lambda s: s["start"])
        self.assertEqual([(s["start"], s["blows"], s["taken"]) for s in laid],
                         [(30, 3, False), (40, 2, True), (50, 1, False)])


class SimulatedRows(unittest.TestCase):
    def _row(self, **changes) -> dict:
        row = {"kind": "game", "war_starts": [44], "cities_lost_100": 1,
               "rival_openings": [{"turn": 44, "power": 3.5}],
               "trace": [{"turn": t, "alive": True, "cities": c, "units_lost_to_majors": u}
                         for t, c, u in ((40, 3, 1), (50, 3, 2), (60, 2, 4), (70, 2, 5),
                                         (80, 4, 9), (90, 4, 9))],
               "chair_tactics": {"naval share of city strikes through turn 60": [1.0, 4.0],
                                 "naval share of city strikes through turn 100": [2.0, 20.0]}}
        row.update(changes)
        return row

    def test_the_lines_are_read_at_the_marks(self):
        record = cost.simulated_first_war(self._row())
        self.assertEqual((record["turn"], record["cities"], record["power"]), (44, 3, 3.5))
        self.assertIs(record["fewer_10"], True)        # the mark at 60 against the one at 40
        self.assertEqual(record["span_10"], 20)
        self.assertIs(record["fewer_30"], False)       # the mark at 80: it founded two
        self.assertIs(record["dead_40"], False)
        self.assertAlmostEqual(record["units_lost_30"], 30.0 * 8 / 40)

    def test_a_dead_seat_holds_fewer_and_a_short_trace_says_nothing(self):
        dead = self._row()
        dead["trace"][2] = {"turn": 60, "alive": False, "cities": 0}
        self.assertIs(cost.simulated_first_war(dead)["fewer_10"], True)
        short = self._row()
        short["trace"] = short["trace"][:2]
        record = cost.simulated_first_war(short)
        self.assertIsNone(record["fewer_10"])
        self.assertIsNone(record["dead_40"])
        self.assertIsNone(record["units_lost_30"])

    def test_a_row_with_no_war_or_no_trace_gives_no_record(self):
        self.assertIsNone(cost.simulated_first_war(self._row(war_starts=[])))
        self.assertIsNone(cost.simulated_first_war(self._row(trace=[])))
        self.assertIsNone(cost.simulated_first_war(self._row(war_starts=[5])))   # before a mark

    def test_the_blows_come_from_the_chairs_census(self):
        rows = [self._row(), self._row(chair_tactics={"gate: held": [1.0, 2.0]}),
                self._row(chair_tactics={})]
        report = cost.simulated_report(rows)
        self.assertEqual(report["blows"][60], {"games": 2, "blows": 4.0, "ships": 1.0,
                                               "cities_lost": None})
        self.assertEqual(report["blows"][100], {"games": 2, "blows": 20.0, "ships": 2.0,
                                                "cities_lost": 2})
        self.assertEqual(report["war"]["wars"], 3)
        self.assertEqual(report["war"]["fewer_10"], (3, 3))


class Report(unittest.TestCase):
    def test_the_report_prints_both_sides_and_writes_json(self):
        with tempfile.TemporaryDirectory() as name:
            root = Path(name)
            two = ((10, 10), (20, 20))
            events = _peace(1, 39, cities=two)
            events += [_state(turn, cities=two, at_war=(1,)) for turn in range(40, 46)]
            events += [_blow(41, at=(20, 20)), _blow(42, at=(20, 20), kind="UNIT_GALLEY"),
                       _blow(43, at=(20, 20), health=(120, 100), walls=(50, 30)),
                       _blow(44, at=(20, 20)), _lost(46, 2)]
            events += [_state(turn, cities=two[:1], at_war=(1,)) for turn in range(46, 101)]
            _write(root, "civvis-t1-20261220T010101Z", _summary(), events)
            rows = root / "rows.jsonl"
            rows.write_text(json.dumps(SimulatedRows()._row()) + "\nnot json\n"
                            + json.dumps({"kind": "header"}) + "\n")
            out = root / "out.json"
            buffer = io.StringIO()
            with contextlib.redirect_stdout(buffer):
                code = cost.main(["--root", str(root), "--rows", str(rows), "--json", str(out)])
            text = buffer.getvalue()
            self.assertEqual(code, 0)
            self.assertIn("1 live six-player Deity games against RHAI", text)
            self.assertIn("1 simulated rows", text)
            self.assertIn("through turn  60: live   4.0 blows, 1.00 cities lost,   4.0 blows a "
                          "city lost, ships  25%", text)
            self.assertIn("chairs  20.0 blows, 1.00 cities lost,  20.0 blows a city lost", text)
            self.assertIn("walls standing:    1 blows,  20.0 health and 20.0 of the walls", text)
            self.assertIn("the city taken in 1 of   1 = 100%", text)
            body = json.loads(out.read_text())
            self.assertEqual(body["live"]["war"]["lost_10"], [1, 1])
            self.assertEqual(body["chairs"]["blows"]["100"]["cities_lost"], 1)

    def test_no_games_says_to_pull(self):
        with tempfile.TemporaryDirectory() as name:
            with self.assertRaises(SystemExit) as raised:
                cost.report(Path(name))
            self.assertIn("live_ledger.py pull", str(raised.exception))


if __name__ == "__main__":
    unittest.main()
