"""Check the accounting on interleaved workers with unused seed reservations."""
from contextlib import redirect_stderr, redirect_stdout
from copy import deepcopy
import hashlib
import io
import json
import math
from pathlib import Path
import tempfile
import unittest

import gene_batch_throughput as report


def header(start):
    return dict(kind="header", players=2, city_states=0, map="continents", width=24, height=16,
                randomize_civs=True, player_contract="observed-player-v1", turns=250, speed="online",
                difficulty="prince", design="independent", all_seats=True, contested_field="",
                difficulty_rotate="", barbarian_difficulty="deity", target_mix="science,culture",
                victories="science,culture,diplomatic,score",
                rivals="", genes=["a", "b"], prior=[0.25, 0.25], start_seed=start,
                build=dict(binary_sha256="d" * 64, genes_sha256="a" * 64, commit="b" * 40, dirty=False),
                victory_mask="cycle:none,diplomatic",
                batch=dict(seed_first=start, seed_last=start + 2, target_games=3, target_seats=6))


def game(start, index, weight):
    seed = start + index
    return [dict(kind="game", game=index, seed=seed, seat=i, winner=0, win=i == 0,
                 score_share=0.5, turn=50 * weight, unit_turns=(5 + 2 * i) * weight,
                 victory="science", difficulty="prince", victories_off=["diplomatic"] if seed % 2 else [],
                 player_target="science", civ=civ, genome="01", cpu_secs=weight * 2, secs=weight * 3)
            for i, civ in enumerate(("Japan", "Rome"))]


class Throughput(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name)
        a, b = header(40), header(43)
        self.batch = dict(id="first", rows="frozen.jsonl", created_at="2026-12-01T10:00:00Z",
                          source=dict(commit="b" * 40, binary_sha256="d" * 64),
                          complete_games=3, complete_seats=6, goal_completed_games=3,
                          reservations=[deepcopy(h["batch"]) for h in (a, b)],
                          victory_mask=a["victory_mask"],
                          deadline=dict(frozen_rows="frozen.jsonl", actual_completed_games=3,
                                        raw_rows="raw.jsonl", dropped_trailing_records=0,
                                        cutoff_at="2026-12-01T10:00:12+00:00"))
        x, y = game(40, 0, 1), game(43, 0, 2)
        self.records = [a, b, y[1], x[0], y[0], x[1], *game(40, 1, 3)]

    def write(self, extra=b""):
        data = "".join(json.dumps(r) + "\n" for r in self.records).encode()
        if self.batch.get("deadline", {}).get("cutoff_at"):
            self.batch["deadline"]["raw_rows_sha256"] = hashlib.sha256(data + extra).hexdigest()
        (self.path / "scheduler-state.json").write_text(json.dumps({"current": self.batch}))
        (self.path / "frozen.jsonl").write_bytes(data)
        (self.path / "raw.jsonl").write_bytes(data + extra)

    def read(self, **kw):
        self.write()
        return report.analyze(self.path, **kw)

    def finish_goal(self):
        self.batch["completed_at"] = self.batch.pop("deadline")["cutoff_at"]
        self.batch["last_status"] = dict(complete_games=3, complete_seats=6, header_records=2)
        for worker in self.batch["reservations"]:
            worker["returncode"] = "multi_segment_child"

    def test_goal_rate_ends_before_analysis_even_after_a_worker_restart(self):
        deadline = self.read()
        self.finish_goal()
        self.batch["frozen_at"] = "2026-12-01T10:03:15Z"
        self.batch["reservations"][0]["returncode"] = "launcher_gone_after_restart"
        full = self.read()
        self.assertEqual(full, dict(deadline, boundary="goal"))
        self.assertEqual(math.prod(report.factors(deadline, full).values()), 1)
        with redirect_stdout(io.StringIO()) as table:
            report.main([str(self.path)])
        self.assertIn("without a deadline checksum", table.getvalue())

    def test_incomplete_or_running_goal_is_ineligible(self):
        self.finish_goal()
        for row, key, value in [(self.batch, "completed_at", None), (self.batch, "goal_completed_games", 4),
                                (self.batch["reservations"][1], "returncode", None),
                                (self.batch["last_status"], "header_records", 3),
                                (self.batch["last_status"], "complete_games", 2),
                                (self.batch["last_status"], "complete_seats", 5)]:
            with self.subTest(key=key):
                old = row[key]
                row[key] = value
                with self.assertRaises(ValueError):
                    self.read()
                row[key] = old

    def test_missing_deadline_cannot_fall_back_to_local_hash(self):
        self.finish_goal()
        self.batch["raw_rows"] = "raw.jsonl"
        with self.assertRaisesRegex(ValueError, "completed goal"):
            self.read()
        self.batch.pop("raw_rows")
        self.batch["rows"] = "rows-deadline-cutoff.jsonl"
        with self.assertRaisesRegex(ValueError, "completed goal"):
            self.read()

    def test_goal_reached_while_a_future_cut_was_pending(self):
        self.finish_goal()
        self.batch["deadline"] = dict(deadline_at="2026-12-01T10:00:15Z")
        self.assertEqual(self.read()["boundary"], "goal")
        self.batch["deadline"]["deadline_at"] = "2026-12-01T10:00:05Z"
        with self.assertRaisesRegex(ValueError, "incomplete deadline"):
            self.read()
        self.batch["deadline"].update(deadline_at="2026-12-01T10:00:15Z", frozen_rows="frozen.jsonl")
        with self.assertRaisesRegex(ValueError, "incomplete deadline"):
            self.read()

    def test_unmasked_goals_keep_a_separate_profile(self):
        self.finish_goal()
        rotated = self.read()
        self.batch.pop("victory_mask")
        for h in self.records[:2]:
            h["victory_mask"] = ""
        with self.assertRaisesRegex(ValueError, "rules"):
            self.read()
        for row in self.records[2:]:
            row.pop("victories_off")
        plain = self.read()
        self.assertEqual(plain["masks"], {"none": plain["total"]})
        with self.assertRaisesRegex(ValueError, "different lobbies"):
            report.factors(plain, rotated)

    def test_counts_the_game_clock_once_and_the_units_for_each_seat(self):
        r = self.read()
        self.assertEqual(r["games_per_hour"], 900)
        self.assertEqual(r["effective_cores"], 1)
        self.assertEqual(r["total"]["games"], 3)
        self.assertEqual(r["total"]["cpu_seconds"], 12)
        self.assertEqual(r["total"]["turns"], 300)
        self.assertEqual(r["total"]["unit_turns"], 72)
        self.assertAlmostEqual(r["total"]["cpu_ms_per_unit_turn"], 1000 / 6)
        self.assertEqual(r["workers"]["40"]["games"], 2)
        self.assertEqual(r["workers"]["43"]["games"], 1)
        self.assertEqual(r["masks"]["diplomatic"]["cpu_seconds"], 10)

    def test_ratios_reconstruct_change_with_all_four_factors_different(self):
        before = self.read()
        self.batch["deadline"]["cutoff_at"] = "2026-12-01T10:00:08Z"
        for row in self.records[2:]:
            row["turn"] //= 2
            row["unit_turns"] *= 3
            row["cpu_secs"] *= 2
        after = self.read()
        f = report.factors(before, after)
        self.assertEqual(f["cores"], 3)
        self.assertEqual(f["length"], 2)
        self.assertAlmostEqual(f["units"], 1 / 6)
        self.assertAlmostEqual(f["cost"], 1.5)
        self.assertAlmostEqual(math.prod(f.values()), after["games_per_hour"] / before["games_per_hour"])

    def test_refuses_different_lobbies(self):
        first = self.read()
        self.records[0]["width"] = self.records[1]["width"] = 30
        with self.assertRaisesRegex(ValueError, "lobbies"):
            report.factors(first, self.read())

    def test_requires_frozen_rows_under_the_publication(self):
        self.batch["rows"] = "ongoing.jsonl"
        with self.assertRaisesRegex(ValueError, "frozen"):
            self.read()
        self.batch["deadline"]["frozen_rows"] = self.batch["rows"] = "../other.jsonl"
        with self.assertRaisesRegex(ValueError, "outside"):
            self.read()

    def test_rejects_changed_build_and_mixed_workers(self):
        self.batch["source"]["binary_sha256"] = "a" * 64
        with self.assertRaisesRegex(ValueError, "build"):
            self.read()
        self.batch["source"]["binary_sha256"] = "d" * 64
        self.records[1]["prior"] = [0.75, 0.25]
        with self.assertRaisesRegex(ValueError, "settings"):
            self.read()

    def test_checks_bytes_even_when_replacement_looks_valid(self):
        self.write()
        frozen = self.path / "frozen.jsonl"
        frozen.write_bytes(frozen.read_bytes().replace(b"Japan", b"China"))
        with self.assertRaisesRegex(ValueError, "changed"):
            report.analyze(self.path)

    def test_matches_a_truncated_ledger_to_its_full_hash(self):
        self.batch["deadline"]["dropped_trailing_records"] = 1
        self.write(b'\n{"seat":0,"tu')
        self.assertEqual(report.analyze(self.path)["total"]["games"], 3)
        with (self.path / "raw.jsonl").open("ab") as handle:
            handle.write(b"r")
        with self.assertRaisesRegex(ValueError, "deadline"):
            report.analyze(self.path)
        self.write()
        with self.assertRaisesRegex(ValueError, "deadline"):
            report.analyze(self.path)

    def test_refuses_a_single_changed_rule(self):
        first = self.read()
        self.records[0]["barbarian_difficulty"] = self.records[1]["barbarian_difficulty"] = "king"
        with self.assertRaisesRegex(ValueError, "lobbies"):
            report.factors(first, self.read())
        self.records[0]["difficulty_rotate"] = "prince,king"
        with self.assertRaisesRegex(ValueError, "difficulty"):
            self.read()

    def test_invalid_number_or_disagreement_between_seats(self):
        rec = self.records[2]
        for name, bad in [("cpu_secs", False), ("cpu_secs", -1), ("cpu_secs", float("nan")),
                          ("cpu_secs", 99), ("unit_turns", 2.6), ("unit_turns", -1)]:
            with self.subTest(field=name, bad=bad):
                prev = rec[name]
                rec[name] = bad
                with self.assertRaisesRegex(ValueError, "CPU"):
                    self.read()
                rec[name] = prev

    def test_detects_game_replacement_even_if_totals_match(self):
        self.records[-2:] = game(40, 0, 3)
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.read()

    def test_detects_missing_rows_workers_and_bad_reservations(self):
        seat = self.records.pop()
        with self.assertRaisesRegex(ValueError, "incomplete"):
            self.read()
        self.records.append(seat)
        self.batch["reservations"].append(header(46)["batch"])
        with self.assertRaisesRegex(ValueError, "missing worker"):
            self.read()
        self.batch["reservations"][0]["seed_last"] += 1
        with self.assertRaisesRegex(ValueError, "reservation"):
            self.read()

    def test_rejects_bad_mask_and_disabled_winner(self):
        for row in self.records[-2:]:
            row["victories_off"] = []
        with self.assertRaisesRegex(ValueError, "rules"):
            self.read()
        for row in self.records[-2:]:
            row.update(victories_off=["diplomatic"], victory="diplomatic")
        with self.assertRaisesRegex(ValueError, "rules"):
            self.read()

    def test_legacy_counter_is_explicit_and_not_silently_clipped(self):
        for row in self.records[-2:]:
            row["turn"] = 251
        with self.assertRaisesRegex(ValueError, "turn"):
            self.read()
        run = self.read(include_legacy_counter=True)
        self.assertEqual(run["legacy_counters"], 1)
        self.assertEqual(run["total"]["turns"], 401)
        with redirect_stdout(io.StringIO()) as table:
            report.main(["--include-legacy-counter", str(self.path)])
        self.assertIn("one above the limit included in totals  1", table.getvalue())
        for row in self.records[-2:]:
            row["turn"] += 1
        with self.assertRaisesRegex(ValueError, "turn"):
            self.read(include_legacy_counter=True)

    def test_clock_and_totals(self):
        self.batch["complete_seats"] += 1
        with self.assertRaisesRegex(ValueError, "totals"):
            self.read()
        self.batch["deadline"]["cutoff_at"] = self.batch["created_at"]
        with self.assertRaisesRegex(ValueError, "times"):
            self.read()

    def test_cli(self):
        self.write()
        out = io.StringIO()
        with redirect_stdout(out):
            report.main(["--json", str(self.path)])
        self.assertEqual(json.loads(out.getvalue()), [self.read()])
        with redirect_stdout(io.StringIO()) as table:
            report.main([str(self.path)])
        self.assertIn("900.0", table.getvalue())
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            report.main([str(self.path)] * 2)


if __name__ == "__main__":
    unittest.main()
