#!/usr/bin/env python3
"""The event report adds up what a planted game recorded."""

from __future__ import annotations

import contextlib
import gzip
import io
import json
import os
import random
import sqlite3
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import civ6_events as ev


def game(root: Path, name: str, rows: list) -> Path:
    path = root / name / "events.jsonl"
    path.parent.mkdir(parents=True)
    text = "\n".join(row if isinstance(row, str) else json.dumps(row) for row in rows) + "\n"
    path.write_text(text.ljust(ev.MIN_GAME_BYTES, " ") + "\n")
    return path


def packed(root: Path, name: str, rows: list, summary: dict | None = None) -> Path:
    """A run as the ledger keeps it."""
    folder = root / name
    folder.mkdir(parents=True)
    # Random digits, because blanks would pack to nothing and read as a fragment.
    noise = random.Random(name).randbytes(ev.MIN_GAME_BYTES // 10).hex()
    with gzip.open(folder / "events.jsonl.gz", "wt") as handle:
        handle.write("\n".join(json.dumps(row) for row in [*rows, {"kind": "noise", "x": noise}]) + "\n")
    (folder / "summary.json").write_text(json.dumps(summary or {}))
    return folder / "events.jsonl.gz"


def state(units: list[tuple[int, int, int]]) -> dict:
    return {"kind": "state", "units": [{"id": i, "x": x, "y": y} for i, x, y in units]}


def order(kind: str, subject: int, verb: str = "FORTIFY", turn: int = 5, reason: str | None = None) -> dict:
    row = {"kind": kind, "order_kind": "unit", "verb": verb, "subject": subject, "turn": turn}
    return row if reason is None else {**row, "reason": reason}


def plot_chunk(turn: int, plots: list[dict]) -> dict:
    return {"kind": "tiles", "turn": turn, "plots": plots}


def standing(turn: int, unit: int, x: int, y: int) -> dict:
    return {"kind": "state", "turn": turn, "units": [{"id": unit, "x": x, "y": y}]}


def strike(unit: int, length: int = 2, end: tuple[int, int] = (3, 4), kind: str = "UNIT_APOSTLE") -> dict:
    return {"kind": "strike", "verb": "ATTACK", "turn": 5, "unit": unit, "x": 3, "y": 4, "unit_kind": kind,
            "native_move_path_known": True, "native_move_path_length": length,
            "native_move_path_this_turn_end": {"x": end[0], "y": end[1], "turn": 1}}


def noop(unit: int, frm: list[int], want: list[int], why: str = "cannot_start") -> dict:
    return {"kind": "move_noop", "unit": unit, "from": frm, "want": want, "why": why}


class Reports(unittest.TestCase):
    def setUp(self):
        self.holder = tempfile.TemporaryDirectory()
        self.root = Path(self.holder.name)

    def tearDown(self):
        self.holder.cleanup()

    def read(self, runs: int, **choice) -> list[str]:
        return [path.parent.name for path in ev.recent_games(self.root, runs, **choice)[0]]

    def test_a_fragment_is_not_a_game(self):
        game(self.root, "whole", [{"kind": "state"}])
        small = self.root / "tiny" / "events.jsonl"
        small.parent.mkdir()
        small.write_text("{}\n")
        self.assertEqual(self.read(9), ["whole"])

    def test_newest_games_come_first(self):
        old = game(self.root, "old", [{"kind": "x"}])
        new = game(self.root, "new", [{"kind": "x"}])
        os.utime(old, (1000, 1000))
        os.utime(new, (2000, 2000))
        self.assertEqual(self.read(1), ["new"])

    def with_newer_experiments(self) -> None:
        """One normal game, two experiments after it, one before it."""
        for age, name in ((1000, "older-solo"), (2000, "normal"), (3000, "solo-a"), (4000, "solo-b")):
            log = game(self.root, name, [order("order_failed", 1, reason=name.replace("-", "_"))])
            os.utime(log, (age, age))
            if "solo" in name:
                (log.parent / "native-diagnostic.json").write_text('{"label": "a trial"}')

    def test_an_experiment_does_not_push_out_a_normal_game(self):
        self.with_newer_experiments()
        self.assertEqual(self.read(1), ["normal"])
        self.assertEqual(ev.recent_games(self.root, 1)[1], 2, "only the newer ones were passed over")
        self.assertEqual(self.read(2, experiments=True), ["solo-b", "solo-a"])

    def report(self, *argv: str) -> str:
        out = io.StringIO()
        with (mock.patch("sys.argv", ["civ6_events.py", "failures", *argv]),
              mock.patch.object(ev, "RUN_ROOT", self.root), contextlib.redirect_stdout(out)):
            self.assertEqual(ev.main(), 0)
        return out.getvalue()

    def test_the_report_says_what_it_left_out(self):
        self.with_newer_experiments()
        said = self.report("--runs", "1")
        self.assertIn("1 logs read, 1 games; 2 newer experiment logs left out", said)
        self.assertIn("normal 1", said)
        self.assertNotIn("solo_b", said)

    def test_a_named_folder_and_the_switch_read_experiments(self):
        self.with_newer_experiments()
        for argv in (["--experiments"], ["--root", str(self.root)]):
            said = self.report(*argv)
            self.assertIn("4 logs read", said)
            self.assertNotIn("left out", said)

    def test_a_named_folder_is_read_whole(self):
        for number in range(11):
            game(self.root, f"seat{number}", [{"kind": "state"}])
        self.assertIn("8 logs read", self.report())
        self.assertIn("11 logs read", self.report("--root", str(self.root)))
        self.assertIn("3 logs read", self.report("--root", str(self.root), "--runs", "3"))

    def test_the_ledger_is_read_packed_and_without_its_experiments(self):
        failed = order("order_failed", 1, reason="stuck")
        ledger = self.root / "ledger"
        packed(ledger, "civvis-20261222T010000Z", [failed])
        packed(ledger, "solo-20261224T010000Z", [failed], {"diagnostic": {"label": "a trial"}})
        with mock.patch.object(ev, "LEDGER_ROOT", ledger):
            said = self.report("--ledger")
            self.assertIn("2 logs read", self.report("--ledger", "--experiments"))
        self.assertIn("1 logs read, 1 games; 1 newer experiment logs left out", said)
        self.assertIn("stuck 1", said)

    def test_a_copied_log_is_as_old_as_its_game(self):
        for stamp, copied in (("20261220T010000Z", 3000), ("20261224T010000Z", 1000), ("20261222T010000Z", 2000)):
            os.utime(game(self.root, f"civvis-t12-{stamp}", [{"kind": "x"}]), (copied, copied))
        self.assertEqual([name[-16:-8] for name in self.read(9)], ["20261224", "20261222", "20261220"])

    def test_a_missing_folder_holds_no_games(self):
        self.assertEqual(ev.recent_games(self.root / "none", 8), ([], 0))

    def test_the_ledger_folder_is_where_pull_copies_to(self):
        import live_ledger

        self.assertEqual(ev.LEDGER_ROOT, live_ledger.CACHE_DEFAULT / "runs")

    def test_the_mark_is_the_one_the_ledger_reads(self):
        import civ6_ladder

        log = game(self.root, "solo", [{"kind": "state"}])
        summary = log.parent / "summary.json"
        self.assertNotIn("diagnostic", civ6_ladder.with_diagnostic({}, summary))
        (log.parent / ev.EXPERIMENT_MARK).write_text('{"label": "a trial"}')
        self.assertIn("diagnostic", civ6_ladder.with_diagnostic({}, summary))

    def test_kinds_count_games_and_fields(self):
        logs = [game(self.root, "a", [{"kind": "turn", "n": 1}, {"kind": "turn", "m": 2}])]
        table = ev.kinds(logs)
        self.assertEqual(table["turn"]["count"], 2)
        self.assertEqual(len(table["turn"]["games"]), 1)
        self.assertTrue({"n", "m"} <= table["turn"]["fields"])

    def test_a_torn_line_is_skipped(self):
        logs = [game(self.root, "a", ['{"kind": "tu', {"kind": "turn"}])]
        self.assertEqual(ev.kinds(logs)["turn"]["count"], 1)

    def test_failures_give_a_rate_and_collapse_numbers_in_reasons(self):
        rows = [
            order("order_verified", 1),
            order("order_failed", 2, reason="gone:12"),
            order("order_failed", 3, reason="gone:99"),
        ]
        row = ev.failures([game(self.root, "a", rows)])[0]
        self.assertEqual((row["total"], row["failed"]), (3, 2))
        self.assertAlmostEqual(row["rate"], 2 / 3)
        self.assertEqual(row["reasons"], [("gone:N", 2)])

    def test_a_retried_order_is_one_order(self):
        rows = [order("order_failed", 1, reason="stuck") for _ in range(3)]
        row = ev.failures([game(self.root, "a", rows)])[0]
        self.assertEqual((row["total"], row["failed"]), (1, 1))
        self.assertEqual(row["reasons"], [("stuck", 1)])

    def test_an_order_that_fails_then_works_did_not_fail(self):
        rows = [order("order_failed", 1, reason="stuck"), order("order_verified", 1)]
        row = ev.failures([game(self.root, "a", rows)])[0]
        self.assertEqual((row["total"], row["failed"], row["recovered"]), (1, 0, 1))
        self.assertEqual(row["reasons"], [])

    def test_the_same_order_next_turn_is_another_order(self):
        rows = [order("order_failed", 1, turn=5, reason="stuck"), order("order_failed", 1, turn=6, reason="stuck")]
        self.assertEqual(ev.failures([game(self.root, "a", rows)])[0]["failed"], 2)

    def test_the_same_turn_in_another_log_is_another_order(self):
        logs = [game(self.root, name, [order("order_failed", 1, reason="stuck")]) for name in ("a", "b")]
        self.assertEqual(ev.failures(logs)[0]["failed"], 2)

    def test_most_failures_come_first_whatever_the_rate(self):
        rows = [order("order_failed", 1, verb="RARE", reason="x")]
        rows += [order("order_failed", n, verb="COMMON", reason="x") for n in (2, 3)]
        rows += [order("order_verified", n, verb="COMMON") for n in (4, 5, 6, 7)]
        self.assertEqual([row["verb"] for row in ev.failures([game(self.root, "a", rows)])], ["COMMON", "RARE"])

    def test_every_sitting_of_a_game_belongs_to_that_game(self):
        names = ["civvis-20261110T024805Z", "civvis-20261110T024805Z-cont1", "civvis-20261110T024805Z-cont12"]
        self.assertEqual({ev.game_of(Path("/runs") / name / "events.jsonl") for name in names},
                         {"civvis-20261110T024805Z"})

    def test_a_verb_with_arguments_groups_under_its_head(self):
        rows = [{"kind": "order_verified", "order_kind": "unit", "verb": "IMPROVE:FARM"}]
        self.assertEqual(ev.failures([game(self.root, "a", rows)])[0]["verb"], "IMPROVE")

    def test_a_strike_with_no_host_path_is_named(self):
        rows = [strike(1, length=0), order("order_failed", 1, verb="ATTACK", reason="target_unharmed")]
        table = ev.strike_paths([game(self.root, "a", rows)])
        self.assertEqual(dict(table[("religious", "no_path")]), {"missed": 1})

    def test_a_strike_reaching_its_target_lands(self):
        rows = [strike(1, end=(3, 4), kind="UNIT_WARRIOR"), order("order_verified", 1, verb="ATTACK")]
        table = ev.strike_paths([game(self.root, "a", rows)])
        self.assertEqual(dict(table[("military", "reaches_target")]), {"landed": 1})

    def test_a_path_ending_elsewhere_stops_short(self):
        rows = [strike(1, end=(2, 4)), order("order_failed", 1, verb="ATTACK", reason="x")]
        self.assertEqual(dict(ev.strike_paths([game(self.root, "a", rows)])[("religious", "stops_short")]), {"missed": 1})

    def test_a_resent_strike_counts_once(self):
        rows = [strike(1, length=0), strike(1, length=0), order("order_failed", 1, verb="ATTACK", reason="x")]
        self.assertEqual(ev.strike_paths([game(self.root, "a", rows)])[("religious", "no_path")]["missed"], 1)

    def test_a_retry_that_worked_is_a_landed_strike(self):
        rows = [strike(1, end=(3, 4)), order("order_failed", 1, verb="ATTACK", reason="x"),
                order("order_verified", 1, verb="ATTACK")]
        self.assertEqual(dict(ev.strike_paths([game(self.root, "a", rows)])[("religious", "reaches_target")]), {"landed": 1})

    def test_a_strike_with_no_verdict_is_not_guessed(self):
        self.assertEqual(dict(ev.strike_paths([game(self.root, "a", [strike(1, length=0)])])), {})

    def test_unread_path_data_is_unknown(self):
        rows = [{**strike(1), "native_move_path_known": False}, order("order_verified", 1, verb="ATTACK")]
        self.assertIn(("religious", "unknown"), ev.strike_paths([game(self.root, "a", rows)]))

    def test_a_failed_order_is_filed_under_the_plot_it_stood_on(self):
        rows = [
            plot_chunk(4, [{"x": 3, "y": 4, "im": "IMPROVEMENT_LUMBER_MILL", "f": "FEATURE_FOREST"}]),
            standing(5, 1, 3, 4),
            order("order_failed", 1, verb="REMOVE_FEATURE", reason="no_improvement"),
        ]
        table = ev.order_plots([game(self.root, "a", rows)])
        self.assertEqual(dict(table[("REMOVE_FEATURE", "IMPROVEMENT_LUMBER_MILL", "FEATURE_FOREST", "-")]), {"failed": 1})

    def test_an_order_that_worked_is_filed_under_the_plot_before_it(self):
        rows = [
            plot_chunk(4, [{"x": 3, "y": 4, "f": "FEATURE_FOREST"}]),
            standing(5, 1, 3, 4),
            plot_chunk(5, [{"x": 3, "y": 4}]),
            order("order_verified", 1, verb="REMOVE_FEATURE"),
        ]
        table = ev.order_plots([game(self.root, "a", rows)])
        self.assertEqual(dict(table[("REMOVE_FEATURE", "-", "FEATURE_FOREST", "-")]), {"worked": 1})

    def test_the_unit_stands_where_its_own_turn_left_it(self):
        rows = [
            plot_chunk(4, [{"x": 3, "y": 4, "r": "RESOURCE_STONE"}, {"x": 9, "y": 9, "r": "RESOURCE_DEER"}]),
            standing(5, 1, 0, 0), standing(5, 1, 3, 4), standing(6, 1, 9, 9),
            order("order_failed", 1, verb="HARVEST_RESOURCE", reason="x"),
        ]
        self.assertIn(("HARVEST_RESOURCE", "-", "-", "RESOURCE_STONE"), ev.order_plots([game(self.root, "a", rows)]))

    def test_named_verbs_leave_the_rest_out(self):
        rows = [
            standing(5, 1, 3, 4),
            order("order_failed", 1, verb="HARVEST_RESOURCE", reason="x"),
            order("order_failed", 1, verb="FORTIFY", reason="x"),
        ]
        table = ev.order_plots([game(self.root, "a", rows)], ["FORTIFY"])
        self.assertEqual([key[0] for key in table], ["FORTIFY"])

    def test_a_city_order_has_no_plot(self):
        rows = [standing(5, 1, 3, 4), {**order("order_failed", 1, reason="x"), "order_kind": "produce"}]
        self.assertEqual(dict(ev.order_plots([game(self.root, "a", rows)])), {})

    def test_a_unit_no_frame_saw_is_left_out(self):
        self.assertEqual(dict(ev.order_plots([game(self.root, "a", [order("order_failed", 1, reason="x")])])), {})

    def test_flags_can_sit_among_the_verbs(self):
        game(self.root, "a", [standing(5, 1, 3, 4), order("order_failed", 1, reason="x")])
        out = io.StringIO()
        argv = ["civ6_events.py", "plots", "FORTIFY", "--root", str(self.root), "IMPROVE"]
        with mock.patch("sys.argv", argv), contextlib.redirect_stdout(out):
            self.assertEqual(ev.main(), 0)
        self.assertIn("FORTIFY", out.getvalue())

    def stall(self, units_last, frames=None):
        """One unit told to step onto (3, 4) on turn 5, which stayed put."""
        first = [{"id": 1, "x": 3, "y": 3, "moves": 2}, {"id": 2, "x": 3, "y": 4, "moves": 2}]
        rows = [
            {"kind": "state", "turn": 5, "units": first},
            {"kind": "state", "turn": 5, "units": units_last},
            order("order_failed", 1, verb="MOVE_TO", reason="did_not_move"),
        ]
        path = game(self.root, "a", rows)
        planted = sqlite3.connect(path.parent / "orders.sqlite")
        planted.execute("create table orders (turn, seq, kind, subject, verb, x, y, frame)")
        planted.execute("insert into orders values (5, 1, 'unit', 1, 'MOVE_TO', 3, 4, 0)")
        planted.commit()
        planted.close()
        return ev.stalled_moves([path])

    def test_a_stall_behind_a_unit_that_left(self):
        table = self.stall([{"id": 1, "x": 3, "y": 3, "moves": 2}, {"id": 2, "x": 9, "y": 9, "moves": 0}])
        self.assertEqual(dict(table), {"behind_a_unit_that_left": 1})

    def test_a_stall_behind_a_unit_that_stayed(self):
        table = self.stall([{"id": 1, "x": 3, "y": 3, "moves": 2}, {"id": 2, "x": 3, "y": 4, "moves": 2}])
        self.assertEqual(dict(table), {"behind_a_unit_that_stayed": 1})

    def test_a_unit_that_spent_its_movement_is_not_a_stall(self):
        self.assertEqual(dict(self.stall([{"id": 1, "x": 3, "y": 3, "moves": 0}])), {})

    def test_a_run_with_no_order_database_is_not_guessed(self):
        rows = [standing(5, 1, 3, 4), order("order_failed", 1, verb="MOVE_TO", reason="did_not_move")]
        self.assertEqual(dict(ev.stalled_moves([game(self.root, "a", rows)])), {})

    def step(self, start, end, plots, moves=(), others=()):
        """Unit 1 told on turn 5 to step from `start` to `end`; `moves` are the host's own."""
        units = [{"id": 1, "x": start[0], "y": start[1]}, *({"id": 9 + n, "x": x, "y": y} for n, (x, y) in enumerate(others))]
        rows = [plot_chunk(4, [{"x": x, "y": y, **plot} for (x, y), plot in plots.items()]),
                {"kind": "state", "turn": 5, "units": units},
                {"kind": "host_move", "turn": 5, "unit": 77, "from_x": 0, "from_y": 0, "x": 1, "y": 0}]
        rows += [{"kind": "host_move", "turn": 5, "unit": 1, "from_x": a[0], "from_y": a[1], "x": b[0], "y": b[1]} for a, b in moves]
        path = game(self.root, f"g{len(list(self.root.iterdir()))}", rows)
        order_row = {"kind": "unit", "verb": "MOVE_TO", "subject": 1, "x": end[0], "y": end[1]}
        (path.parent / "decisions.jsonl").write_text(json.dumps({"decision": {"turn": 5, "frame": 0}, "orders": [order_row]}) + "\n")
        return {key: dict(outcomes) for key, outcomes in ev.steps_by_ground([path]).items()}

    def test_a_step_is_judged_by_where_the_host_moved_the_unit(self):
        plots = {(3, 2): {"t": "TERRAIN_GRASS"}, (4, 2): {"t": "TERRAIN_PLAINS_HILLS"}}
        there, beside = ((3, 2), (4, 2)), (3, 3)
        for moves, outcome in ((([there]), "made"), ([], "stood"), ([((3, 2), beside)], "fell_short"),
                               ([((3, 2), beside), (beside, (4, 2))], "went_round")):
            self.assertEqual(self.step((3, 2), (4, 2), plots, moves), {("land", "-"): {outcome: 1}})

    def test_a_shore_is_filed_by_its_land_side_both_ways(self):
        plots = {(3, 2): {"t": "TERRAIN_COAST"}, (4, 2): {"t": "TERRAIN_GRASS_HILLS", "d": "DISTRICT_HARBOR"}}
        self.assertEqual(self.step((3, 2), (4, 2), plots), {("shore, hills", "DISTRICT_HARBOR"): {"stood": 1}})
        self.assertEqual(self.step((4, 2), (3, 2), plots), {("shore, hills", "-"): {"stood": 1}})

    def test_a_marked_cliff_is_read_on_the_edge_the_host_means(self):
        """`IsWOfCliff` (1) is a plot WEST of the cliff: the cliff is on its east edge."""
        land, water = {"t": "TERRAIN_GRASS_HILLS", "cf": 1}, {"t": "TERRAIN_COAST"}
        self.assertEqual(self.step((3, 2), (4, 2), {(3, 2): land, (4, 2): water}), {("shore, marked cliff", "-"): {"stood": 1}})
        self.assertEqual(self.step((3, 2), (2, 2), {(3, 2): land, (2, 2): water}), {("shore, hills", "-"): {"stood": 1}})

    def test_the_two_sides_of_an_edge_carry_opposite_bits(self):
        opposite = {1: 8, 2: 16, 4: 32, 8: 1, 16: 2, 32: 4}
        for start in ((4, 4), (4, 5)):
            touching = [(x, y) for x in range(2, 7) for y in range(2, 8) if ev._edge(start, (x, y))]
            self.assertEqual(sorted(ev._edge(start, end) for end in touching), sorted(opposite))
            for end in touching:
                self.assertEqual(ev._edge(end, start), opposite[ev._edge(start, end)])

    def test_a_step_onto_our_own_unit_is_filed_apart(self):
        plots = {(3, 2): {"t": "TERRAIN_GRASS"}, (4, 2): {"t": "TERRAIN_GRASS"}}
        self.assertEqual(self.step((3, 2), (4, 2), plots, others=[(4, 2)]), {("onto our own unit", "-"): {"stood": 1}})

    def test_a_walk_of_several_plots_is_not_a_step(self):
        plots = {(3, 2): {"t": "TERRAIN_GRASS"}, (6, 2): {"t": "TERRAIN_GRASS"}}
        self.assertEqual(self.step((3, 2), (6, 2), plots), {})

    def test_a_noop_is_judged_by_the_next_state(self):
        rows = [
            noop(1, [0, 0], [1, 1]), noop(2, [0, 0], [1, 1]), noop(3, [0, 0], [1, 1]), noop(4, [0, 0], [1, 1]),
            state([(1, 1, 1), (2, 0, 0), (3, 5, 5)]),
        ]
        table = ev.noop_outcomes([game(self.root, "a", rows)])
        self.assertEqual(dict(table["cannot_start"]), {"reached": 1, "stayed": 1, "elsewhere": 1, "gone": 1})

    def test_a_noop_with_no_later_state_is_not_guessed(self):
        self.assertEqual(dict(ev.noop_outcomes([game(self.root, "a", [noop(1, [0, 0], [1, 1])])])), {})


if __name__ == "__main__":
    unittest.main()
