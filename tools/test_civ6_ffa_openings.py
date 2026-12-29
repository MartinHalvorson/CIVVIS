"""Synthetic checks of private evidence handling. No gameplay recordings are embedded."""

import hashlib
import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from copy import deepcopy
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.civ6_control import ffa_openings as audit  # noqa: E402


def fixture(seed=817520, *, leader="LEADER_TRAJAN", map_id="pangaea", refuse=None, triple=False):
    """The first production choice differs on 9. The first observed shortfall is on 20."""
    settings = dict(terms="cpl-ffa", observation="player", teams=False, majors=10, speed="online",
                    turn_structure="simultaneous", difficulty="prince", bonuses={str(i): 0 for i in range(10)},
                    profile="cpl_practice", map=map_id, refuse=refuse)
    leaders = [leader] + ["LEADER_" + key for key in
                         ("DIDO", "HOJO", "AMBIORIX", "TOMYRIS", "GITARJA", "KUPE", "QIN", "AMANITORE", "PETER_GREAT")]
    reference = dict(format=audit.SIM, arm="reference", seed=seed, leader=leader,
                     civ="Rome" if leader == "LEADER_TRAJAN" else "Korea", map=map_id,
                     seat=0, agent="control", roster=["control"] + ["opponent"] * 9, leaders=leaders,
                     start_id=audit.fingerprint([seed, map_id, leader]), rules_id=audit.fingerprint(settings),
                     settings=settings, orders=dict(aborted=False, forced=0, dropped=0, unplanned_seats=0, lost_seats=0),
                     samples=[dict(turn=1, cities=0, pop=0, raw_prod=0.0, sci=0.0, cul=0.0)] +
                             [dict(turn=t, cities=3, pop=11, raw_prod=30.0, sci=22.5, cul=10.0, settlers=0)
                              for t in (10, 20, 30, 50, 80)],
                     decisions=[dict(turn=1, kind="civic", choice="code_of_laws"),
                                dict(turn=1, kind="found_city", choice="[2,3]"),
                                dict(turn=9, kind="produce", choice="settler"),
                                dict(turn=20, kind="research", choice="mining")],
                     result=dict(finished=True, first=False, winner=9, turn=170, victory="science"))
    candidate = deepcopy(reference)
    candidate.update(arm="candidate", agent="trial")
    candidate["roster"][0] = "trial"
    candidate["result"].update(first=True, winner=0)
    candidate["decisions"][:2] = reversed(candidate["decisions"][:2])
    candidate["decisions"][2]["choice"] = "builder"
    candidate["decisions"][3]["choice"] = "pottery"
    candidate["samples"][1]["raw_prod"] = 27.01
    candidate["samples"][2].update(cities=2, settlers=1, raw_prod=27.0)
    candidate["samples"][3].update(cities=2, sci=23.5)
    result = [reference, candidate]
    if triple:
        baseline = deepcopy(candidate)
        baseline.update(arm="baseline", agent="previous")
        baseline["roster"][0] = "previous"
        baseline["samples"][3].update(cities=1, sci=24.5)
        result.append(baseline)
    return result


def clocks(rows):
    for row in rows:
        row["clock"] = [dict(turn=t, limit_ms=900, elapsed_ms=600, missed_defenses=0) for t in range(1, 80)]


class Evidence(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def save(self, name, data):
        path = self.root / name
        if isinstance(data, list):
            path.write_text("".join(json.dumps(row) + "\n" for row in data))
        elif isinstance(data, bytes):
            path.write_bytes(data)
        else:
            path.write_text(json.dumps(data, indent=2))
        return path

    def receipt(self, name, data):
        return dict(file=name, sha256=audit.digest(self.save(name, data)))

    def analyze(self, rows, **options):
        return audit.report([self.save("runs.jsonl", rows)], **options)

    def test_first_decision_precedes_observed_cost_and_does_not_imply_causation(self):
        rows = fixture()
        report = audit.report([self.save("a.json", rows[0]), self.save("b.json", rows[1])])
        case, = report["cases"]
        self.assertEqual(case["first_decision"], dict(turn=9, kind="produce", reference_only=["settler"],
                                                       candidate_only=["builder"]))
        self.assertEqual(case["first_gap"]["turn"], 20)
        self.assertEqual(case["first_gap"]["metrics"], ["cities", "raw_prod"])
        self.assertEqual(case["first_gap"]["context_delta"], {"settlers": 1})
        self.assertEqual(case["first_gap"]["first_change_turns"], {"produce": 9})
        self.assertEqual(case["first_by_kind"]["research"]["turn"], 20)
        self.assertEqual(case["first_by_kind"]["research"]["candidate_only"], ["pottery"])
        self.assertEqual(case["first_gap"]["preceding"], [case["first_decision"]])
        self.assertEqual(case["checkpoints"][30]["delta"]["cities"], -1)
        self.assertEqual(case["checkpoints"][30]["delta"]["sci"], 1.0)
        self.assertEqual(case["missing"], [])
        self.assertEqual(case["clock"], "unmeasured")
        self.assertIsNone(case["narrowed_without_widening"])
        self.assertNotIn(str(rows[0]["seed"]), json.dumps(report))

    def test_identical_trace_has_no_manufactured_gap_or_decision(self):
        rows = fixture()
        rows[1]["samples"] = rows[0]["samples"]
        rows[1]["decisions"] = rows[0]["decisions"]
        report = self.analyze(rows)
        case = report["cases"][0]
        self.assertIsNone(case["first_gap"])
        self.assertIsNone(case["first_decision"])
        self.assertIs(case["identical_trace"], True)
        self.assertEqual(report["cohorts"][0]["identical_traces"], 1)
        rows[1]["milestones"] = {"city2": 10}
        self.assertIs(self.analyze(rows)["cases"][0]["identical_trace"], False)

    def test_observation_precedes_actions_and_exact_ten_percent_is_a_gap(self):
        rows = fixture()
        for row in rows:
            row["samples"] = row["samples"][:2]
            row["samples"][1].update(raw_prod=17.0, mil=30)
            row["decisions"] = [dict(turn=10, kind="produce", choice=row["agent"])]
            row["result"].update(finished=False, winner=None, first=None, turn=10, victory=None)
        rows[1]["samples"][1].update(raw_prod=15.3, mil=30.123456)
        case = self.analyze(rows)["cases"][0]
        self.assertIsNone(case["first_decision"])
        self.assertEqual(case["first_gap"]["metrics"], ["raw_prod"])
        self.assertEqual(case["first_gap"]["context_delta"], {"settlers": 0, "mil": 0.12346})

    def test_city_breakdown_separates_site_choice_from_output_on_shared_tiles(self):
        rows = fixture()
        for row in rows:
            row["samples"] = [row["samples"][0], row["samples"][3]]
        rows[0]["towns"] = [
            dict(turn=30, pos=[1, 2], pop=5, production=15, building="settler"),
            dict(turn=30, pos=[4, 6], pop=4, production=10),
            dict(turn=30, pos=[8, 6], pop=2, production=5)]
        rows[1]["towns"] = [
            dict(turn=30, pos=[1, 2], pop=4, production=11, building="worker"),
            dict(turn=30, pos=[7, 4], pop=7, production=13)]
        rows[1]["samples"][-1]["raw_prod"] = 24
        report = self.analyze(rows)
        case = report["cases"][0]
        self.assertEqual(report["cohorts"][0]["checkpoints"][30]["median_site_delta"],
                         {"common_production": -4, "unmatched_production": -2})
        sites = case["first_gap"]["sites"]
        self.assertEqual((sites["common_sites"], sites["reference_only"], sites["candidate_only"]), (1, 2, 1))
        self.assertEqual((sites["common_production"], sites["unmatched_production"]), (-4, -2))
        self.assertEqual(sites["largest_common_drops"], [dict(pos=(1, 2), production=-4, pop=-1,
                                                              reference_build="settler", candidate_build="worker")])
        self.assertEqual(sites, case["checkpoints"][30]["sites"])
        improved = audit.site_delta({(2, 3): {"production": 2}}, {(2, 3): {"production": 2.1}})
        self.assertEqual(improved["largest_common_drops"], [])
        rows[0]["towns"][-1]["production"] = 4
        with self.assertRaisesRegex(ValueError, "seat totals"):
            self.analyze(rows)
        rows[1]["towns"][0]["pos"] = [7, 4]
        rows[0]["towns"][-1]["production"] = 5
        with self.assertRaisesRegex(ValueError, "duplicate city"):
            self.analyze(rows)

    def test_exact_milestone_lag_is_censored_at_common_horizon(self):
        rows = fixture()
        rows[0]["milestones"] = dict(city2=16, city3=29, first_route=28, feudalism=82)
        rows[1]["milestones"] = dict(city2=19, city3=28, first_route=81, feudalism=89)
        changes = self.analyze(rows)["cases"][0]["milestone_changes"]
        self.assertEqual(changes["city2"], dict(reference=16, candidate=19, delay=3))
        self.assertEqual(changes["city3"]["delay"], -1)
        self.assertEqual(changes["first_route"], dict(reference=28, candidate=None, delay=None))
        self.assertNotIn("feudalism", changes)

    def test_partial_samples_are_neither_filled_forward_nor_scored_as_losses(self):
        rows = fixture()
        rows[1]["result"].update(finished=False, first=None, winner=None, victory=None, turn=50)
        rows[1]["samples"].pop()
        review = self.analyze(rows)
        group = review["cohorts"][0]
        self.assertEqual(group["scored"], 0)
        self.assertIsNone(group["net_firsts"])
        self.assertEqual(group["outcomes"], {"partial": 1})
        self.assertNotIn(80, group["checkpoints"])
        self.assertEqual(review["cases"][0]["missing"], [80])

    def test_outcome_flips_and_medians_never_cross_conditions(self):
        rows = fixture()
        rows[1]["orders"].update(forced=3, lost_seats=4, unplanned_seats=8, dropped=11)
        second = fixture(8)
        second[0]["result"].update(first=True, winner=0)
        second[1]["result"].update(first=False, winner=8)
        second[1]["samples"][3]["cities"] = 4
        rejected = fixture(9)
        rejected[0]["orders"]["aborted"] = True
        other = fixture(10, refuse="both")
        report = self.analyze(rows + second + rejected + other)
        first, retry = report["cohorts"]
        self.assertEqual(first["outcomes"], {"gained_first": 1, "lost_first": 1, "aborted": 1})
        self.assertEqual(first["first_gap_counts"], {"cities": 2, "raw_prod": 2})
        self.assertEqual(first["preceding_change_counts"], {"produce": 2})
        self.assertEqual(first["clock_checks"], {"unmeasured": 2})
        self.assertEqual(first["identical_traces"], 0)
        self.assertEqual(first["scored"], 2)
        self.assertEqual(first["net_firsts"], 0)
        self.assertEqual(first["checkpoints"][30]["median_delta"]["cities"], 0.0)
        self.assertEqual(retry["net_firsts"], 1)
        self.assertEqual(retry["condition"]["refuse"], "both")
        self.assertEqual(report["cases"][0]["order_counts"]["candidate"]["forced"], 3)

    def test_changed_opponents_within_a_pair_fail_and_across_pairs_are_separate(self):
        rows = fixture()
        rows[0]["roster"][5] = "other"
        with self.assertRaisesRegex(ValueError, "opponents"):
            self.analyze(rows)
        rows[1]["roster"][5] = "other"
        self.assertEqual(len(self.analyze(rows + fixture(7))["cohorts"]), 2)

    def test_malformed_or_inconsistent_data_cannot_pass_as_a_pair(self):
        def replace(row, *path):
            for k in path[:-2]:
                row = row[k]
            row[path[-2]] = path[-1]

        for path in [("seed", 4), ("seat", 1), ("leader", "LEADER_HOJO"), ("civ", "Maya"),
                     ("rules_id", "a" * 64), ("start_id", "b" * 64), ("leaders", 4, "LEADER_MENELIK"),
                     ("samples", 0, "cities", 1), ("samples", 1, "turn", 1), ("samples", 0, "turn", 2),
                     ("samples", 2, "raw_prod", float("nan")), ("samples", 1, "pop", True),
                     ("settings", "teams", 0), ("decisions", 3, "turn", 171),
                     ("decisions", 0, "turn", 8), ("decisions", 2, "choice", []),
                     ("result", "winner", 10), ("result", "winner", False), ("result", "first", 1),
                     ("result", "turn", 79), ("result", "first", False), ("result", "finished", False),
                     ("result", "finished", 1), ("orders", "aborted", 0), ("orders", "forced", -1)]:
            rows = fixture()
            replace(rows[1], *path)
            with self.subTest(path=path), self.assertRaises(ValueError):
                self.analyze(rows)
        with self.assertRaisesRegex(ValueError, "repeated arm"):
            self.analyze(fixture() * 2)
        with self.assertRaisesRegex(ValueError, "missing reference"):
            self.analyze(fixture()[1:])
        with self.assertRaisesRegex(ValueError, "no pairs"):
            audit.report([])

    def test_both_arms_must_meet_the_private_ffa_contract(self):
        for key, bad in dict(terms="royal-rumble", majors=8, profile="stock", teams=True, speed="standard",
                             turn_structure="sequential", difficulty="deity", observation="observer", refuse="all",
                             bonuses={"0": 1}, map="lakes").items():
            rows = fixture()
            for row in rows:
                row["settings"][key] = bad
                row["rules_id"] = audit.fingerprint(row["settings"])
            with self.subTest(key=key), self.assertRaises(ValueError):
                self.analyze(rows)
        for value in ("1", "A" * 64, None):
            rows = fixture()
            for row in rows:
                row["start_id"] = value
            with self.assertRaisesRegex(ValueError, "digest"):
                self.analyze(rows)
        rows = fixture()
        for row in rows:
            row["settings"]["refuse"] = "pacts"
        with self.assertRaisesRegex(ValueError, "settings digest"):
            self.analyze(rows)
        self.assertEqual(audit.fingerprint({"test": "é"}), hashlib.sha256('{"test":"é"}'.encode()).hexdigest())

    def test_there_must_be_ten_distinct_known_simulator_civilizations(self):
        for replacement in ("LEADER_TRAJAN", "LEADER_JULIUS_CAESAR", "LEADER_UNKNOWN"):
            rows = fixture()
            for row in rows:
                row["leaders"][2] = replacement
            with self.subTest(replacement=replacement), self.assertRaises(ValueError):
                self.analyze(rows)
        rows = fixture()
        for row in rows:
            row["leader"] = "LEADER_HOJO"
        with self.assertRaisesRegex(ValueError, "leader lineup"):
            self.analyze(rows)

    def test_identity_checks_apply_even_to_agreeing_traces(self):
        for seat in (10, -1, True):
            rows = fixture()
            for row in rows:
                row["seat"] = seat
            with self.subTest(seat=seat), self.assertRaisesRegex(ValueError, "invalid focal seat"):
                self.analyze(rows)
        rows = fixture()
        for row in rows:
            row["civ"] = " "
        with self.assertRaisesRegex(ValueError, "focal identity"):
            self.analyze(rows)
        rows = fixture()
        for row in rows:
            row["roster"][9] = ""
        with self.assertRaisesRegex(ValueError, "opponents"):
            self.analyze(rows)

    def test_deficit_narrowing_needs_all_cells_equal_clocks_and_no_missed_defense(self):
        rows = fixture(triple=True)
        clocks(rows)
        case = self.analyze(rows)["cases"][0]
        self.assertEqual(case["checkpoints"][30]["deficit_closed"]["cities"], 1)
        self.assertEqual(case["checkpoints"][30]["deficit_closed"]["sci"], 0)
        self.assertIs(case["narrowed_without_widening"], True)
        rows[1]["samples"][-1]["cul"] -= 1
        self.assertIs(self.analyze(rows)["cases"][0]["narrowed_without_widening"], False)
        for key, value, expected in [("limit_ms", 901, "incomplete_or_unequal_limits"),
                                     ("elapsed_ms", 601, "slower_than_baseline"), ("elapsed_ms", 901, "over_budget"),
                                     ("missed_defenses", 1, "missed_defense")]:
            changed = deepcopy(rows)
            changed[1]["clock"][-1][key] = value
            case = self.analyze(changed)["cases"][0]
            self.assertEqual(case["clock"], expected)
            self.assertIsNone(case["narrowed_without_widening"])
        rows[-1]["samples"].pop()
        self.assertIsNone(self.analyze(rows)["cases"][0]["narrowed_without_widening"])
        rows[0]["clock"].pop()
        self.assertEqual(audit.clock_check({r["arm"]: r for r in rows}), "incomplete_or_unequal_limits")

    def packet(self):
        rows = fixture(triple=True)
        clocks(rows)
        packet = dict(format=audit.STUDY, scope="private-ffa-opening-review", participant="control",
                      opening=self.receipt("start.save", b"synthetic save"),
                      rules=self.receipt("settings.json", rows[0]["settings"]),
                      consent=self.receipt("permission", b"synthetic private permission"), captures=[])
        for role, row in zip(("human", "controller", "controller"), rows):
            row.update(format=audit.CAPTURE, pilot=role, start_id=packet["opening"]["sha256"],
                       rules_id=packet["rules"]["sha256"])
            for key in ("seed", "result", "orders"):
                del row[key]
            packet["captures"].append(self.receipt(row["arm"] + ".json", row))
        return packet

    def test_human_evidence_is_distinguished_without_awarding_human_wins(self):
        packet = self.packet()
        sims = fixture()
        sims[0].update(pilot="human", skill="grandmaster")
        report = self.analyze([packet] + sims)
        human, control = report["cohorts"]
        self.assertEqual(control["condition"]["reference_kind"], "simulator_control")
        self.assertEqual(human["condition"]["reference_kind"], "human_with_consent_file")
        self.assertEqual(human["outcomes"], {"opening_only": 1})
        self.assertEqual(human["measured_triples"], 1)
        self.assertEqual(human["scored"], 0)
        packet["skill"] = self.receipt("skill", b"synthetic FFA skill record")
        kind = self.analyze(packet)["cohorts"][0]["condition"]["reference_kind"]
        self.assertEqual(kind, "human_with_ffa_skill_file")

    def test_private_save_receipts_capture_identity_and_consent_are_binding(self):
        packet = self.packet()
        (self.root / "start.save").write_bytes(b"other board")
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            self.analyze(packet)
        packet = self.packet()
        packet["participant"] = "someone_else"
        with self.assertRaisesRegex(ValueError, "human reference"):
            self.analyze(packet)
        packet["participant"] = "control"
        packet["consent"]["file"] = str(self.root / "permission")
        with self.assertRaisesRegex(ValueError, "relative evidence"):
            self.analyze(packet)
        packet["consent"] = packet["rules"]
        with self.assertRaisesRegex(ValueError, "reused evidence"):
            self.analyze(packet)
        packet["consent"] = dict(file="../outside", sha256="a" * 64)
        with self.assertRaisesRegex(ValueError, "invalid private evidence"):
            self.analyze(packet)
        with self.assertRaisesRegex(ValueError, "unsupported trace"):
            audit.report([self.root / "reference.json"])

    def holdout(self, rows):
        ref = rows[0]
        planned = {k: ref[k] for k in ("seed", "map", "leader", "seat", "rules_id", "leaders", "roster")}
        planned.update(refuse=None, agents={row["arm"]: row["agent"] for row in rows})
        manifest = dict(format="civvis-ffa-holdout-1", development=[self.receipt("train.jsonl", fixture())],
                        cases=[planned])
        path = self.save("plan.json", manifest)
        return dict(holdout=path, expect=audit.digest(path))

    def test_holdout_plan_rejects_overlap_and_substitutions(self):
        fresh = fixture(12, map_id="highlands", leader="LEADER_SEONDEOK")
        lock = self.holdout(fresh)
        self.assertEqual(self.analyze(fresh, **lock)["split"], "declared_holdout")
        with self.assertRaisesRegex(ValueError, "incomplete holdout"):
            self.analyze(fresh + fixture(13, map_id="lakes", leader="LEADER_SEONDEOK"), **lock)
        changed = deepcopy(fresh)
        changed[1]["agent"] = changed[1]["roster"][0] = "unplanned"
        with self.assertRaisesRegex(ValueError, "unplanned holdout"):
            self.analyze(changed, **lock)
        for rows in (fixture(12, map_id="highlands"), fixture(12, leader="LEADER_SEONDEOK"),
                     fixture(map_id="highlands", leader="LEADER_SEONDEOK")):
            with self.assertRaisesRegex(ValueError, "development|exposed"):
                self.analyze(rows, **self.holdout(rows))
        lock = self.holdout(fresh)
        self.save("train.jsonl", fixture(42))
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            self.analyze(fresh, **lock)
        with self.assertRaisesRegex(ValueError, "plan digest"):
            self.analyze(fresh, holdout=lock["holdout"], expect="0" * 64)
        with self.assertRaisesRegex(ValueError, "together"):
            self.analyze(fresh, holdout=lock["holdout"])

    def test_cli_summarizes_private_files_or_fails_closed(self):
        path = self.save("records.jsonl", fixture())
        out = io.StringIO()
        with patch.object(sys, "argv", ["audit", str(path), "--summary"]), redirect_stdout(out):
            audit.main()
        report = json.loads(out.getvalue())
        self.assertEqual(report["pairs"], 1)
        self.assertNotIn("cases", report)
        self.assertNotIn("choice", out.getvalue())
        self.assertNotIn(str(self.root), out.getvalue())
        path.write_text('{"arm":"reference","arm":"candidate"}')
        with patch.object(sys, "argv", ["audit", str(path)]), redirect_stderr(io.StringIO()), \
                self.assertRaises(SystemExit) as stopped:
            audit.main()
        self.assertEqual(stopped.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
