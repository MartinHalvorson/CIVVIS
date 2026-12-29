"""Synthetic private FFA series. No real board or human profile is needed."""

from collections import Counter
from contextlib import redirect_stderr, redirect_stdout
from copy import deepcopy
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.civ6_control import ffa_series as series  # noqa: E402
from tools.test_civ6_ffa_openings import fixture  # noqa: E402


def encode(rows):
    return "".join(json.dumps(row) + "\n" for row in rows).encode()


def sample(plan, i=0):
    game = plan["games"][i]
    rows = fixture(seed=game["seed"], map_id=game["map"], refuse=game["refuse"])
    for row in rows:
        row["agent"] = game[row["arm"]]
        row["seat"] = game["seat"]
        row["leader"] = row["leaders"][game["seat"]]
        row["roster"] = game["opponents"].split(",")
        row["roster"].insert(row["seat"], row["agent"])
        row["settings"].update(binary_sha256=plan["executable"], start="balanced", barbarians=False,
                               resources="bbm_abundant", minor_start="settlers", capital_yields="maximum",
                               disasters=0, limit=250, minors=15, world_age="new", visibility="after_upkeep",
                               victories=dict.fromkeys(series.VICTORIES, True), order_limit=game.get("order-limit"))
        row["rules_id"] = series.audit.fingerprint(row["settings"])
        row["swaps"] = 0
        row["separation"] = []
        row["reviews"] = []
        n = min(6, game.get("order-limit", 6))
        row["planning"] = [dict(turn=1, elapsed_us=315, orders=6, submitted=n, committed=n,
                                dropped=0, skipped=0, rebound=0, planned_by_kind={"move": 6},
                                committed_by_kind={"move": n}, changes=[])]
        row["orders"].update(planned=60, applied=60)
        for s in row["samples"]:
            s.update(cities_lost=0, happy=0, friends=0, imports=0)
        result = row["result"]
        result["winner"] = row["seat"] if result["first"] else (row["seat"] + 1) % 10
        if game["through"]:
            result.update(turn=game["through"], first=None, finished=False, winner=None, victory=None)
    return rows


def paced_sample(plan):
    """Five seconds per order. The same fifth order first fits on turn six."""
    rows = sample(plan)
    for row in rows:
        row["settings"]["seconds_per_order"] = 5
        row["rules_id"] = series.audit.fingerprint(row["settings"])
        first = row["planning"].pop()
        row["submissions"] = []
        for turn, cap in ((1, 4), (5, 4), (6, 5), (11, 7)):
            n = min(cap, 6)
            row["submissions"].extend(dict(turn=turn, seat=i, planned=6, submitted=n, input_limit=cap)
                                      for i in range(10))
            row["planning"].append(dict(first, turn=turn, clock_seconds=120, elapsed_us=1_000_000,
                                        input_limit=cap, submitted=n, committed=n,
                                        committed_by_kind={"move": n}))
        row["orders"].update(planned=190, applied=190)
        row["calls_per_seat"] = [4] * 10
        move = dict(type="move", unit=12)
        held = dict(turn=5, index=4, reason="defend", order=move, planned=True, submitted=False,
                    committed=None, outcome=None, bound=None, error=None)
        row["reviews"] = [held, dict(held, turn=6, submitted=True, committed=True,
                                    outcome="committed", bound=move)]
    return rows


class Series(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name) / "study"
        self.binary = self.root.with_name("sim")
        self.binary.write_text("unused", encoding="utf-8")

    def create(self, pairs=1, **kwargs):
        self.expected = series.prepare(self.root, self.binary, candidate="trial", seed=1, pairs=pairs, **kwargs)
        return series.load(self.root, self.expected)

    def review(self):
        return series.review(self.root, self.expected)

    def test_pacing_applies_the_public_base_time_only_at_every_boundary(self):
        for first, last, seconds in ((1, 5, 30), (6, 10, 35), (11, 20, 45), (21, 30, 65),
                                     (31, 50, 70), (51, 75, 75), (76, 100, 80), (101, 250, 85)):
            for turn in (first, last):
                for cost in (1, 5, 24):
                    self.assertEqual((seconds - 6) // cost, series.turn_limit(turn, None, cost))

    def test_paced_cli_submits_the_announced_limit_and_accounts_for_each_turn(self):
        args = ["prepare", str(self.root), str(self.binary), "--candidate", "trial", "--seed", "1",
                "--pairs", "1", "--seconds-per-order", "5"]
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            series.main([*args, "--order-limit", "4"])
        with redirect_stdout(io.StringIO()) as out:
            self.assertEqual(0, series.main(args))
        self.expected = out.getvalue().strip()
        plan = series.load(self.root, self.expected)
        self.assertEqual(5, plan["options"]["seconds_per_order"])
        rows = paced_sample(plan)
        rows[1]["planning"][2]["elapsed_us"] += 1

        def fake(command, stdout, stderr, check):
            self.assertEqual("5", command[command.index("--seconds-per-order") + 1])
            self.assertNotIn("--order-limit", command)
            stdout.write(encode(rows))
            return subprocess.CompletedProcess(command, 0)

        with patch.object(series.subprocess, "run", side_effect=fake):
            series.play_one(self.root, 0, self.binary, plan["games"][0], plan["executable"])
        result = self.review()
        self.assertEqual({"committed": 1, "withheld": 1}, result["decisions"]["candidate"]["defend"])
        self.assertEqual(19, result["focal_orders"]["candidate"]["submitted"])
        self.assertEqual(0, result["planning_us"]["reference"]["over_one_second"])
        self.assertEqual(1, result["planning_us"]["candidate"]["over_one_second"])

    def test_paced_receipts_require_correct_limits_for_all_seats_and_the_planner(self):
        plan = self.create(seconds_per_order=5)
        for location, key, value in (("submissions", "input_limit", None), ("submissions", "input_limit", 4.0),
                                     ("submissions", "submitted", 5), ("planning", "input_limit", None),
                                     ("planning", "input_limit", 5), ("planning", "submitted", 3),
                                     ("reviews", "submitted", True)):
            rows = paced_sample(plan)
            item = rows[1][location][9 if location == "submissions" else 0]
            if value is None:
                item.pop(key)
            else:
                item[key] = value
            with self.subTest(location=location, key=key, value=value), self.assertRaises(ValueError):
                series.read_pair(encode(rows), plan["games"][0], plan["executable"])
        # A different budget applied consistently to one opponent still violates the drill.
        rows = paced_sample(plan)
        rows[0]["submissions"][9].update(input_limit=5, submitted=5)
        rows[0]["orders"]["planned"] += 1
        with self.assertRaisesRegex(ValueError, "per-turn"):
            series.read_pair(encode(rows), plan["games"][0], plan["executable"])
        for name in ("submissions", "calls_per_seat", "planning"):
            rows = paced_sample(plan)
            del rows[1][name]
            with self.subTest(missing=name), self.assertRaises(ValueError):
                series.read_pair(encode(rows), plan["games"][0], plan["executable"])
        for field, value in (("seconds_per_order", 5.0), ("seconds_per_order", 4), ("order_limit", 4),
                             ("seconds_per_order", None), ("order_limit", None)):
            rows = paced_sample(plan)
            for row in rows:
                if value is None:
                    row["settings"].pop(field)
                else:
                    row["settings"][field] = value
                row["rules_id"] = series.audit.fingerprint(row["settings"])
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                series.read_pair(encode(rows), plan["games"][0], plan["executable"])

    def test_paced_equal_players_can_differ_in_elapsed_time_and_truncate_separation(self):
        plan = self.create(seconds_per_order=5, reference="trial")
        row = paced_sample(plan)[0]
        entry = dict(turn=5, seat=8, orders=[dict(type="move")] * 5, submitted=4,
                     cleared_in_plan=True, matched_prefix=True, review=True)
        row["separation"] = [entry, dict(entry, turn=6, submitted=5, review=False)]
        other = deepcopy(row)
        other["arm"] = "candidate"
        other["planning"][0]["elapsed_us"] += 1
        path = series.receipt(self.root, 0)
        path.write_bytes(encode([row, other]))
        self.assertEqual([5, 5], [item["turn"] for item in self.review()["review"]])
        other["separation"][0]["submitted"] = 5
        path.write_bytes(encode([row, other]))
        with self.assertRaisesRegex(ValueError, "separation"):
            self.review()

    def test_default_records_neither_add_nor_accept_pacing_fields(self):
        plan = self.create()
        self.assertNotIn("seconds_per_order", plan["options"])
        self.assertNotIn("seconds-per-order", plan["games"][0])
        rows = sample(plan)
        path = series.receipt(self.root, 0)
        path.write_bytes(encode(rows))
        self.assertNotIn("over_one_second", self.review()["planning_us"]["candidate"])
        rows[1]["planning"][0]["input_limit"] = None
        path.write_bytes(encode(rows))
        with self.assertRaises(ValueError):
            self.review()
        rows = sample(plan)
        for row in rows:
            row["settings"]["seconds_per_order"] = None
            row["rules_id"] = series.audit.fingerprint(row["settings"])
        path.write_bytes(encode(rows))
        with self.assertRaises(ValueError):
            self.review()

    def test_available_time_uses_the_submitted_count_and_skips_empty_plans(self):
        rows = sample(self.create(order_limit=3))
        for row in rows:
            row["submissions"] = [dict(seat=i, planned=6, submitted=3, turn=1) for i in range(10)]
            row["submissions"].append(dict(seat=row["seat"], planned=0, submitted=0, turn=2))
            row["calls_per_seat"] = [1] * 10
            row["calls_per_seat"][row["seat"]] += 1
            call = row["planning"][0]
            call.update(clock_seconds=38, elapsed_us=2_000_000)
            row["planning"].append(dict(call, turn=2, orders=0, submitted=0, committed=0,
                                        planned_by_kind={}, committed_by_kind={}))
        rows[0]["planning"][0]["elapsed_us"] = 40_000_000
        path = series.receipt(self.root, 0)
        path.write_bytes(encode(rows))
        result = self.review()["seconds_per_submission"]
        self.assertEqual(dict(turns=1, median=12, p05=12), result["candidate"])
        self.assertEqual(0, result["reference"]["p05"])
        rows[0]["planning"][0]["clock_seconds"] = -1
        path.write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "clock estimate"):
            self.review()

    def test_a_short_pact_in_a_refusal_trial_cannot_hide_between_checkpoints(self):
        plan = self.create(refuse="pacts")
        rows = sample(plan)
        for row in rows:
            row.update(ages=[], pacts=[])
        event = dict(turn=31, rival=1, alive=True, friendship_until=None, peace_until=37, alliance_until=None)
        rows[0]["pacts"] = [event, dict(event, turn=37, peace_until=None)]
        path = series.receipt(self.root, 0)
        path.write_bytes(encode(rows))
        self.assertEqual(1, self.review()["recorded"])
        for change in (dict(alliance_until=36), dict(friendship_until=36), dict(rival=0), dict(peace_until=31)):
            rows[0]["pacts"][0] = dict(event, **change)
            path.write_bytes(encode(rows))
            with self.assertRaisesRegex(ValueError, "pact"):
                self.review()

    def test_an_era_can_have_multiple_observations_without_a_second_dedication(self):
        row = sample(self.create())[1]
        start = dict(turn=31, world_era=1, age="dark", dedications=[], remaining=1)
        next_turn = dict(start, turn=32, dedications=["monumentality"], remaining=0)
        row.update(pacts=[], ages=[start, next_turn])
        series.check_openings(row, None)
        for change in (dict(world_era=0), dict(remaining=1), dict(turn=31), dict(age="normal"),
                       dict(dedications=["monumentality", "monumentality"])):
            row["ages"][1] = dict(next_turn, **change)
            with self.assertRaisesRegex(ValueError, "dedication"):
                series.check_openings(row, None)

    def test_reviewed_actions_need_matching_receipts_and_unique_indices(self):
        plan = self.create()
        rows = sample(plan)
        row = rows[1]
        order = dict(type="move", unit=7)
        note = dict(turn=1, index=0, order=order, reason="defend", error=None, submitted=True,
                    planned=True, bound=order, outcome="committed", committed=True)
        refusal = dict(note, planned=False, index=None, error="blocked", submitted=False,
                       outcome=None, bound=None, committed=None)
        row["reviews"] = [refusal, note]
        file = series.receipt(self.root, 0)
        file.write_bytes(encode(rows))
        self.assertEqual({"refused": 1, "committed": 1}, self.review()["decisions"]["candidate"]["defend"])
        for edits in (dict(index=6), dict(turn=2), dict(submitted=False), dict(committed=False),
                      dict(bound=None), dict(order=dict(type="buy")), dict(planned=False)):
            with self.subTest(edits=edits), self.assertRaises(ValueError):
                row["reviews"] = [dict(note, **edits)]
                file.write_bytes(encode(rows))
                self.review()
        row["reviews"] = [note, note]
        file.write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.review()
        call = row["planning"][0]
        change = dict(index=0, planned=order, bound=None, outcome="dropped")
        call.update(committed=5, dropped=1, committed_by_kind={"move": 5}, changes=[change])
        row["reviews"] = [note]
        file.write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "decision outcome"):
            self.review()
        note.update(outcome="dropped", committed=False, bound=None)
        file.write_bytes(encode(rows))
        self.assertEqual(1, self.review()["decisions"]["candidate"]["defend"]["dropped"])
        change["planned"] = dict(type="move", unit=11)
        file.write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "disagrees"):
            self.review()

    def test_an_input_limit_can_withhold_a_reviewed_action(self):
        plan = self.create(order_limit=2)
        rows = sample(plan)
        for row in rows:
            row["submissions"] = [dict(seat=i, planned=6, submitted=2, turn=1) for i in range(10)]
            row["calls_per_seat"] = [1] * 10
        rows[1]["reviews"] = [dict(turn=1, index=2, order=dict(type="move"), reason="cover", error=None,
                                   planned=True, submitted=False, outcome=None, bound=None, committed=None)]
        file = series.receipt(self.root, 0)
        file.write_bytes(encode(rows))
        self.assertEqual(1, self.review()["decisions"]["candidate"]["cover"]["withheld"])
        rows[1]["reviews"][0].update(committed=False, outcome="dropped")
        file.write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "decision outcome"):
            self.review()

    def test_changed_orders_cannot_be_counted_again_under_a_different_index(self):
        plan = self.create(order_limit=2)
        rows = sample(plan)
        for row in rows:
            row["submissions"] = [dict(seat=i, planned=6, submitted=2, turn=1) for i in range(10)]
            row["calls_per_seat"] = [1] * 10
        call = rows[1]["planning"][0]
        before, after = dict(type="move", unit=4), dict(type="move", unit=7)
        call.update(planned_by_kind={"move": 2, "fortify": 4}, rebound=1,
                    changes=[dict(index=0, planned=before, bound=after, outcome="committed")])
        note = dict(turn=1, index=1, order=before, reason="defend", error=None, planned=True,
                    submitted=True, outcome="committed", bound=before, committed=True)
        rows[1]["reviews"] = [note]
        path = series.receipt(self.root, 0)
        path.write_bytes(encode(rows))
        self.assertEqual(1, self.review()["decisions"]["candidate"]["defend"]["committed"])
        call.update(committed_by_kind={"move": 1, "fortify": 1})
        path.write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "extra reviewed commitment"):
            self.review()
        call.update(committed_by_kind={"fortify": 2})
        path.write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "receipt kind"):
            self.review()
        call.update(committed=1, committed_by_kind={"move": 1}, dropped=1, rebound=0,
                    changes=[dict(index=0, planned=before, bound=None, outcome="dropped")])
        note.update(index=2, submitted=False, outcome=None, bound=None, committed=None)
        path.write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "extra withheld decision"):
            self.review()
        call["changes"][0]["planned"] = dict(type="trade")
        path.write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "receipt kind"):
            self.review()

    def test_seat_map_and_public_draft_stay_balanced(self):
        plan = self.create(100, draft="public_pressure")
        pairs = Counter((g["map"], g["seat"]) for g in plan["games"])
        self.assertEqual(100, len(pairs))
        for match in plan["games"]:
            seat = match["seat"]
            leaders = match["leaders"].split(",")
            self.assertEqual(10, len(set(leaders)))
            self.assertEqual(10, len({series.draft.CIVILIZATIONS[key] for key in leaders}))
            for key in series.lineup(match["map"], "unrestricted")[:2]:
                self.assertNotIn(key, leaders)
            field = match["opponents"].split(",")
            field.insert(seat, match["candidate"])
            self.assertEqual("ffa-raid", field[(seat + 7) % 10])
            self.assertIn(leaders[(seat + 7) % 10], ("LEADER_HARDRADA", "LEADER_TOMYRIS"))
        self.assertEqual({1}, set(pairs.values()))

    def test_both_banned_civilizations_are_absent_across_variants(self):
        for terrain in series.MAPS:
            banned = series.lineup(terrain, "unrestricted")[:2]
            table = series.lineup(terrain, "two_civilization_bans")
            self.assertTrue(set(map(series.draft.CIVILIZATIONS.get, banned))
                            .isdisjoint(map(series.draft.CIVILIZATIONS.get, table)))

    def test_both_arms_go_first_on_every_map_and_seat(self):
        games = self.create(200)["games"]
        self.assertEqual(list(range(1, 201)), [g["seed"] for g in games])
        for i in range(0, 200, 10):
            self.assertEqual(set(series.MAPS), {g["map"] for g in games[i:i + 10]})
            self.assertEqual(set(range(10)), {g["seat"] for g in games[i:i + 10]})
        for i in (0, 100):
            group = games[i:i + 100]
            self.assertEqual(100, len({(g["seat"], g["map"]) for g in group}))
            self.assertEqual({5}, set(Counter((g["seat"], g["seed"] % 2) for g in group).values()))
        self.assertEqual(200, len({(g["seat"], g["map"], g["seed"] % 2) for g in games}))

    def test_no_cherry_picking_or_repeated_starts(self):
        plan = self.create(2)
        one = sample(plan)
        series.receipt(self.root, 0).write_bytes(encode(one))
        self.assertEqual([1], self.review()["missing"])
        self.assertIsNone(self.review()["firsts"])
        two = sample(plan, 1)
        for row in two:
            row["start_id"] = one[0]["start_id"]
        series.receipt(self.root, 1).write_bytes(encode(two))
        with self.assertRaisesRegex(ValueError, "repeated opening"):
            self.review()
        series.receipt(self.root, 1).write_bytes(encode(sample(plan, 1)))
        report = self.review()
        self.assertEqual(2, report["firsts"]["net_firsts"])
        self.assertEqual(1, report["checkpoints"][30]["delta"]["sci"]["median"])
        series.receipt(self.root, 2).write_bytes(encode(two))
        with self.assertRaisesRegex(ValueError, "unplanned"):
            self.review()

    def test_two_sided_counts_only_changed_firsts(self):
        result = series.paired(["both_first"] + ["neither_first"] * 8 + ["gained_first"] * 7 + ["lost_first"])
        self.assertEqual((2, 8, 6), tuple(result[k] for k in ("reference_first", "candidate_first", "net_firsts")))
        self.assertEqual(18 / 256, result["exact_two_sided"])
        self.assertEqual(1, series.paired(["both_first"])["exact_two_sided"])

    def test_cutoff_can_report_an_opening_but_never_a_series_win(self):
        plan = self.create(through=80, refuse="both")
        rows = sample(plan)
        series.receipt(self.root, 0).write_bytes(encode(rows))
        self.assertIsNone(self.review()["firsts"])
        rows[1]["samples"][-1]["imports"] = 1
        series.receipt(self.root, 0).write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "swap"):
            self.review()

    def test_another_executable_or_settings_or_ordered_field_is_rejected_even_if_paired(self):
        plan = self.create()
        for key, value in (("binary_sha256", "b" * 64), ("visibility", None), ("order_limit", 3),
                           ("resources", "standard"), ("minor_start", "cities"), ("capital_yields", "standard"),
                           ("refuse", "both"), ("disasters", 2), ("victories", {"culture": True}),
                           ("seed", 42), ("agent", "jack"), ("victory", None), ("opponents", None)):
            with self.subTest(key=key):
                rows = sample(plan)
                for row in rows:
                    if key == "opponents":
                        row["roster"][3] = "other"
                    elif key == "victory":
                        row["result"][key] = value
                    elif key in row:
                        row[key] = value
                        row["roster"][row["seat"]] = row["agent"]
                    else:
                        row["settings"][key] = value
                        row["rules_id"] = series.audit.fingerprint(row["settings"])
                series.receipt(self.root, 0).write_bytes(encode(rows))
                with self.assertRaises(ValueError):
                    self.review()

    def test_capped_turns_count_major_submissions_and_never_allow_a_second_turn(self):
        plan = self.create(order_limit=3)
        rows = sample(plan)
        for row in rows:
            row["orders"]["planned"] = 70
            row["submissions"] = [dict(seat=i, planned=6, submitted=3, turn=t) for t in (1, 2) for i in range(10)]
            row["calls_per_seat"] = [2] * 10
            row["planning"].append(dict(row["planning"][0], turn=2, elapsed_us=190))
        path = series.receipt(self.root, 0)
        path.write_bytes(encode(rows))
        self.assertEqual(1, self.review()["recorded"])
        for error in ("extra", "missing", "over", "truncated", "changed"):
            broken = deepcopy(rows)
            counts = broken[0]["submissions"]
            if error == "extra":
                counts.append(counts[0])
            elif error == "missing":
                counts.pop(4)
            elif error == "changed":
                broken[0]["planning"][1]["orders"] += 1
            elif error == "truncated":
                counts.pop()
            else:
                counts[0]["submitted"] = 4
            path.write_bytes(encode(broken))
            with self.assertRaises(ValueError):
                self.review()

    def test_rebound_dropped_and_skipped_orders_have_distinct_slots(self):
        rows = sample(self.create())
        path = series.receipt(self.root, 0)
        before, after = dict(type="move", unit=2), dict(type="move", unit=12)
        call = rows[1]["planning"][0]
        call.update(committed=4, committed_by_kind={"move": 4}, dropped=1, skipped=1, rebound=2, changes=[
            dict(index=1, outcome="committed", planned=before, bound=after),
            dict(index=4, outcome="dropped", planned=before, bound=after),
            dict(index=5, outcome="skipped", planned=before, bound=None)])
        path.write_bytes(encode(rows))
        self.assertEqual(2, self.review()["focal_orders"]["candidate"]["rebound"])
        for change in ({"skipped": 0}, {"submitted": 7}, {"dropped": True}, {"rebound": 3},
                       {"committed_by_kind": {"produce": 4}}, {"changes": call["changes"][:2]},
                       {"changes": [call["changes"][0]] + call["changes"]},
                       {"changes": [dict(call["changes"][0], bound=before)] + call["changes"][1:]}):
            with self.subTest(change=change):
                bad = deepcopy(rows)
                bad[1]["planning"][0].update(change)
                path.write_bytes(encode(bad))
                with self.assertRaises(ValueError):
                    self.review()

    def test_unused_plans_are_reported_and_never_hide_an_aborted_game(self):
        rows = sample(self.create())
        path = series.receipt(self.root, 0)
        rows[1]["orders"].update(lost_seats=20, applied=2, unplanned_seats=1)
        path.write_bytes(encode(rows))
        summary = self.review()
        self.assertEqual(1, summary["firsts"]["candidate_first"])
        self.assertEqual(20, summary["orders"]["candidate"]["lost_seats"])
        self.assertEqual(1, summary["orders"]["candidate"]["unplanned_seats"])
        for key, value in (("aborted", True), ("applied", 75), ("dropped", 59), ("lost_seats", -1)):
            with self.subTest(key=key):
                invalid = deepcopy(rows)
                invalid[1]["orders"][key] = value
                path.write_bytes(encode(invalid))
                with self.assertRaises(ValueError):
                    self.review()

    def test_failed_attempt_survives_an_identical_retry_and_completed_games_are_read_only(self):
        plan = self.create()
        attempts = iter((1, 0))

        def fake(command, stdout, stderr, check):
            self.assertEqual(str(self.binary.resolve()), command[0])
            self.assertEqual(["ffa", "--measure-time"], command[1:3])
            self.assertIn("--opponents", command)
            code = next(attempts)
            if code:
                stderr.write(b"failed attempt")
            stdout.write(b"{" if code else encode(sample(plan)))
            return subprocess.CompletedProcess(command, code)

        args = ["play", str(self.root), str(self.binary), "--expect", self.expected]
        with patch.object(series.subprocess, "run", side_effect=fake) as run, redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit):
                series.main(args)
            self.assertEqual(1, self.review()["incomplete_attempts"])
            self.assertFalse(series.receipt(self.root, 0).exists())
            for _ in range(2):
                with redirect_stdout(io.StringIO()) as out:
                    self.assertEqual(1, series.main(args))
                summary = json.loads(out.getvalue())
                self.assertIsNone(summary["firsts"])
                self.assertEqual(1, summary["outcomes"]["gained_first"])
            self.assertEqual(2, run.call_count)
            self.assertEqual(1, self.review()["incomplete_attempts"])

    def test_only_completed_trades_balance_with_the_measured_seat_in_both_directions(self):
        plan = self.create()
        pair = sample(plan)
        incoming = dict(kind="swap", direction="incoming", committed=1, dropped=1, skipped=0)
        for row in pair:
            row.update(trades=3, swaps=1, market=[
                incoming, dict(incoming, direction="others", committed=9),
                dict(incoming, direction="outgoing", kind="other_trade", committed=2, dropped=0),
                dict(incoming, direction="outgoing", kind="proposal", committed=0, skipped=1)])
            c = row["planning"][0]
            c.update(planned_by_kind=dict(trade=2, propose_deal=2, move=2),
                     committed_by_kind=dict(trade=2, move=2), dropped=1, skipped=1, committed=4,
                     changes=[dict(index=i, planned=dict(type="propose_deal"), bound=None, outcome=state)
                              for i, state in [(1, "dropped"), (3, "skipped")]])
        path = series.receipt(self.root, 0)
        path.write_bytes(encode(pair))
        report = self.review()
        self.assertEqual(1, report["market"]["candidate"]["incoming"]["swap"]["committed"])
        self.assertEqual(1, report["market"]["reference"]["outgoing"]["proposal"]["skipped"])
        for key, value in [("trades", 4), ("swaps", 0), ("market", []),
                           ("market", [*pair[0]["market"], incoming])]:
            with self.subTest(key=key):
                invalid = deepcopy(pair)
                invalid[0][key] = value
                path.write_bytes(encode(invalid))
                with self.assertRaisesRegex(ValueError, "market"):
                    self.review()
        del pair[0]["market"]
        path.write_bytes(encode(pair))
        with self.assertRaisesRegex(ValueError, "different market"):
            self.review()

    def test_builder_replay_tracks_the_birth_window_and_subsequent_jobs_separately(self):
        plan = self.create(audit_builders=True)
        self.assertIs(plan["games"][0]["audit-builders"], True)
        rows = sample(plan)
        path = series.receipt(self.root, 0)
        path.write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "missing builder review"):
            self.review()
        birth = dict(unit=38, turn=60, pos=[3, 2], charges=5, before="serfdom", after="serfdom",
                     action="end_turn", jobs=[dict(turn=61, job="mine")])
        rows[0]["builders"] = []
        rows[1]["builders"] = [birth, dict(birth, unit=39, after=None, jobs=[])]
        path.write_bytes(encode(rows))
        self.assertEqual(dict(units=2, serfdom=1, changed=1, charges=10, jobs=1),
                         self.review()["builders"]["candidate"])
        for edits in (dict(unit=38), dict(charges=True), dict(before="other"),
                      dict(jobs=[dict(turn=59, job="mine")]), dict(jobs=[dict(turn=301, job="mine")])):
            with self.subTest(edits=edits), self.assertRaisesRegex(ValueError, "builder"):
                rows[1]["builders"][1] = {**birth, "unit": 39, **edits}
                path.write_bytes(encode(rows))
                self.review()

    def test_mandatory_answers_are_visible_without_changing_the_primary_comparison(self):
        plan = self.create(pairs=3)
        for i in range(3):
            rows = sample(plan, i)
            if i == 1:
                rows[0]["orders"]["forced"] = 2
                rows[1]["orders"]["forced"] = 1
            series.receipt(self.root, i).write_bytes(encode(rows))
            result = self.review()
            if i < 2:
                self.assertIsNone(result["without_forced"])
        self.assertEqual([dict(fixture=1, reference=2, candidate=1)], result["forced_resolutions"])
        self.assertEqual(3, result["firsts"]["candidate_first"])
        self.assertEqual(dict(pairs=2, outcomes=dict(gained_first=2)), result["without_forced"])

    def test_unconfirmed_separation_withholds_the_whole_series(self):
        plan = self.create()
        rows = sample(plan)
        entry = dict(turn=10, seat=8, orders=[dict(type="move")], submitted=1,
                     cleared_in_plan=True, matched_prefix=False, review=True)
        rows[1]["separation"].append(entry)
        path = series.receipt(self.root, 0)
        path.write_bytes(encode(rows))
        self.assertIsNone(self.review()["firsts"])
        self.assertEqual(8, self.review()["review"][0]["seat"])
        entry["review"] = False
        path.write_bytes(encode(rows))
        with self.assertRaisesRegex(ValueError, "separation"):
            self.review()
        entry["matched_prefix"] = True
        path.write_bytes(encode(rows))
        self.assertEqual(1, self.review()["firsts"]["candidate_first"])

    def test_identical_players_can_differ_only_in_time(self):
        plan = self.create(reference="trial")
        before, _ = sample(plan)
        after = deepcopy(before)
        after["arm"] = "candidate"
        after["planning"][0]["elapsed_us"] = 1
        path = series.receipt(self.root, 0)
        path.write_bytes(encode([before, after]))
        self.assertEqual(315, self.review()["planning_us"]["reference"]["p95"])
        after["decisions"][3]["choice"] = "other"
        path.write_bytes(encode([before, after]))
        with self.assertRaisesRegex(ValueError, "diverged"):
            self.review()

    def test_different_plan_or_binary_cannot_resume(self):
        self.create()
        self.binary.write_text("other", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "executable"):
            series.play(self.root, self.expected, self.binary, 1)
        with self.assertRaisesRegex(ValueError, "digest"):
            series.review(self.root, "b" * 64)
        with self.assertRaises(FileExistsError):
            self.create()

    def test_specialist_fields_and_known_raider_are_fixed_before_play(self):
        for field in series.POOLS:
            for draft in ("random", "public_pressure"):
                plan = series.plan("b" * 64, seed=1000, pairs=20, candidate="trial", field=field, draft=draft)
                for game in plan["games"]:
                    opponents = game["opponents"].split(",")
                    self.assertEqual(9, len(opponents))
                    self.assertNotIn("trial", opponents)
                    if draft == "public_pressure":
                        target = (game["seat"] + 7) % 10
                        position = target - int(target > game["seat"])
                        self.assertEqual("ffa-raid", opponents.pop(position))
                    if field == "industry":
                        self.assertEqual({"moonshot", "foundry"}, set(opponents))
                    if field == "practice":
                        self.assertEqual({"ffa"}, set(opponents))
                    if field == "pressure" and draft == "random":
                        self.assertEqual(2, opponents.count("ffa-raid"))

    def test_distinguish_the_focal_victories_from_other_seats_running_the_same_player(self):
        self.expected = series.prepare(self.root, self.binary, seed=1, pairs=1,
                                       field="practice", candidate="ffa")
        plan = series.load(self.root, self.expected)
        rows = sample(plan)
        series.receipt(self.root, 0).write_bytes(encode(rows))
        report = self.review()
        self.assertEqual(1, report["winners"]["reference"]["ffa"])
        self.assertFalse(report["focal_victories"]["reference"])
        self.assertEqual(1, report["winners"]["candidate"]["ffa"])
        self.assertEqual(1, report["focal_victories"]["candidate"][rows[1]["result"]["victory"]])

    def test_out_of_range_fixtures_are_never_prepared(self):
        for option in (dict(seconds_per_order=0), dict(seconds_per_order=25), dict(seconds_per_order=True),
                       dict(seconds_per_order=2.0), dict(order_limit=4, seconds_per_order=2),
                       dict(order_limit=0), dict(seed=2**64), dict(pairs=0), dict(through=251),
                       dict(candidate="--something"), dict(reference="one,two"), dict(field="edited")):
            with self.assertRaises(ValueError):
                series.plan("a" * 64, **(dict(candidate="ffa", seed=1, pairs=2) | option))


if __name__ == "__main__":
    unittest.main()
