"""Tests for comparing a fixed set of deployment choices on later draws."""
import gzip
import json
import math
from pathlib import Path
import tempfile
import unittest

import gene_deployment_holdout as holdout


def worker(start):
    tags = ["solo", "twin", "v1", "v2", "v3"]
    header = dict(kind="header", design="independent", players=3, all_seats=True,
                  rivals="", contested_field="", turns=250, start_seed=start,
                  genes=tags, screened=tags, families=[tags[2:]], prior=[0.2] * 5,
                  build=dict(binary_sha256="a" * 64, genes_sha256="b" * 64),
                  batch=dict(target_games=4, target_seats=12, seed_first=start,
                             seed_last=start + 3))
    rows = []
    for game, winner in enumerate([0, 1, 0, 2]):
        for i, bits in enumerate(["11100", "00010", "00001"]):
            rows.append(dict(kind="game", seed=start + game, game=game, seat=i, genome=bits,
                             civ=str(i), player_target="culture", difficulty="prince",
                             win=i == winner, winner=winner, victory="culture", turn=200,
                             cpu_secs=10 * (game + 1), score_share=0.5 if i == winner else 0.25))
    return header, rows


class TestDeploymentHoldout(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.before = self.root / "old.json"
        self.after = self.root / "new.json"
        self.h, self.rows = worker(100)

    def ledger(self, path, tags):
        source = dict(profile=dict(design="independent", start_seed=90,
                                   players=3, all_seats=True),
                      batch=dict(target_seats=30, partial=True), seats=12)
        obj = dict(kind="gene_ledger", rules=dict(deployment_genome=tags),
                   reporting_batches=[source], sources=[])
        path.write_text(json.dumps(obj))

    def file(self, name, *items):
        path = self.root / name
        data = "".join(json.dumps(v) + "\n" for v in items).encode()
        path.write_bytes(gzip.compress(data) if name.endswith(".gz") else data)
        return path

    def check(self, before=(), after=("solo",), paths=None):
        self.ledger(self.before, before)
        self.ledger(self.after, after)
        if paths is None:
            paths = [self.file("turns", self.h, *self.rows)]
        return holdout.compare(self.before, self.after, paths)

    def test_same_winning_seats_cannot_double_precision(self):
        single = self.check()["average"]
        twin = self.check(after=["solo", "twin"])
        self.assertEqual(single, twin["average"])
        self.assertEqual(single["win_pp"]["change"], 25)
        self.assertAlmostEqual(single["win_pp"]["se"], math.sqrt(4 / 3 * 4) * 18.75)
        self.assertEqual(single["share_pp"]["change"], 6.25)
        self.assertEqual(twin["evaluation_min_seed"], 100)
        self.assertEqual((twin["games"], twin["seats"], twin["workers"]), (4, 12, 1))

    def test_swapping_versions_uses_one_vote_and_excludes_other_versions(self):
        test = self.check(["v1"], ["v2", "solo"])
        solo, version = test["decisions"]
        self.assertEqual((version["before"], version["after"]), ("v1", "v2"))
        self.assertEqual((version["before_seats"], version["after_seats"]), (4, 4))
        self.assertEqual((solo["win_pp"]["change"], version["win_pp"]["change"]), (25, -25))
        self.assertEqual(test["average"]["win_pp"]["change"], 0)
        # Opposite changes on some maps cancel, with the remaining uncertainty
        # determined by which of the two control seats won.
        self.assertAlmostEqual(test["average"]["win_pp"]["se"], 12.5 * math.sqrt(2 / 3))

    def test_removing_a_version_compares_to_the_whole_family_off(self):
        for row in self.rows:
            if row["seat"] == 1:
                row["genome"] = "00000"
        record, = self.check(["v1"], [])["decisions"]
        self.assertIsNone(record["after"])
        self.assertEqual(record["after_seats"], 4)
        self.assertEqual(record["win_pp"]["change"], -25)

    def test_clock_is_measured_per_turn_and_has_no_wall_fallback(self):
        self.rows[-1]["genome"] = "10001"
        value = self.check()["average"]
        expected = 50 * ((1 + 2 + 3 + 4 + 4) / 5 - (2 + 4 + 6 + 4) / 7)
        self.assertAlmostEqual(value["cpu_ms_per_turn"]["change"], expected)
        self.assertIsNone(value["turns"]["ci95"])
        for row in self.rows[-3:]:
            del row["cpu_secs"]
            row["secs"] = 123.0
        self.assertNotIn("cpu_ms_per_turn", self.check()["average"])

    def test_interleaved_workers_and_separate_files_agree(self):
        h, other = worker(111)
        shuffled = [row for pair in zip(other[::-1], self.rows) for row in pair]
        joined = self.file("joined.gz", self.h, h, *shuffled)
        a = self.file("first", self.h, *self.rows)
        b = self.file("second", h, *other)
        self.assertEqual(self.check(paths=[a, b]), self.check(paths=[joined]))
        with self.assertRaisesRegex(ValueError, "overlapping"):
            self.check(paths=[a, a])

    def test_reservations_matter_even_with_incomplete_training(self):
        self.h, self.rows = worker(99)
        with self.assertRaisesRegex(ValueError, "training windows"):
            self.check()
        source = dict(profile=dict(design="independent", players=3, all_seats=True,
                                   start_seed=1), batch=dict(partial=True), seats=15)
        with self.assertRaisesRegex(ValueError, "partial"):
            holdout.end_of_training(source)

    def test_reject_unknown_unchanged_and_unsupported_deployments(self):
        for a, b in [([], ["unknown"]), (["solo"], ["solo"]), (["v1", "v2"], ["v3"])]:
            with self.subTest(before=a, after=b), self.assertRaises(ValueError):
                self.check(a, b)
        self.h["prior"][0] = 1
        with self.assertRaisesRegex(ValueError, "unavailable"):
            self.check()

    def test_reject_unobserved_arms_and_inconsistent_family_assignments(self):
        with self.assertRaisesRegex(ValueError, "two games"):
            self.check(after=["v1"])
        self.rows[0]["genome"] = "11110"
        with self.assertRaisesRegex(ValueError, "simultaneous"):
            self.check(["v1"], ["v2"])

    def test_reject_changed_build_and_overlap_across_workers(self):
        a = self.file("first", self.h, *self.rows)
        h, rows = worker(104)
        h["build"]["binary_sha256"] = "c" * 64
        b = self.file("second", h, *rows)
        with self.assertRaisesRegex(ValueError, "different builds"):
            self.check(paths=[a, b])
        h, rows = worker(102)
        b = self.file("second", h, *rows)
        with self.assertRaisesRegex(ValueError, "overlapping"):
            self.check(paths=[a, b])

    def test_reject_damaged_or_duplicate_games(self):
        for bad in (self.rows[:-1], self.rows + self.rows[:3]):
            path = self.file("broken", self.h, *bad)
            with self.assertRaises(ValueError):
                self.check(paths=[path])
        for key, bad in [("win", False), ("cpu_secs", 123), ("turn", 251), ("seat", 1)]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                self.h, self.rows = worker(100)
                self.rows[0][key] = bad
                self.check()


if __name__ == "__main__":
    unittest.main()
