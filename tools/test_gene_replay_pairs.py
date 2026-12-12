"""Checks for single-seat comparisons on archived independent screens."""
from contextlib import redirect_stderr, redirect_stdout
import copy
import gzip
import io
import json
from pathlib import Path
import tempfile
import unittest

import gene_replay_pairs as tool


def example(start=20, game=2, original_on=False, winner=1, new_winner=0):
    h = dict(kind="header", design="independent", all_seats=True, contested_field="",
             players=3, start_seed=start, width=74, turns=250, rivals="",
             build=dict(binary_sha256="f" * 64, genes_sha256="a" * 64),
             genes=["a", "b", "c", "c-2"], families=[["c", "c-2"]], prior=[0.25] * 4,
             batch=dict(seed_first=start, seed_last=start + 4, target_games=5, target_seats=15))
    seed = start + game

    def document(flipped):
        who = new_winner if flipped else winner
        rows = [
            dict(kind="game", game=game, seed=seed, seat=i, civ=civ, player_target="score",
                 genome="0100" if i != 0 or original_on != flipped else "0000",
                 difficulty="prince", score_share=0.5 if who == i else 0.25,
                 victory="science", win=i == who, winner=who, turn=191 if flipped else 200)
            for i, civ in enumerate(("Rome", "France", "China"))
        ]
        doc = dict(kind="gene_screen_replay", rows=rows, header=copy.deepcopy(h),
                   seed=seed, game=game, batch_games=5)
        if flipped:
            doc.update(kind="gene_screen_replay_flip",
                       flip=dict(seat=0, tag="b", before=original_on, after=not original_on))
        return doc
    return document(False), document(True)


class TestReplayPairs(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def write(self, name, *records):
        path = self.root / name
        data = "\n".join(map(json.dumps, records)) + "\n"
        if path.suffix == ".gz":
            path.write_bytes(gzip.compress(data.encode()))
        else:
            path.write_text(data, encoding="utf-8")
        return path

    def run_pairs(self, *cases):
        originals = [self.write(f"orig-{i}", original) for i, (original, _) in enumerate(cases)]
        flips = [self.write(f"flip-{i}", flipped) for i, (_, flipped) in enumerate(cases)]
        return tool.report(*tool.pairs(originals, flips))

    def test_count_the_toggled_seat_once_and_orient_by_value(self):
        a, b = example()
        c, d = example(game=1, original_on=True, winner=0, new_winner=1)
        e, f = example(start=100, winner=0, new_winner=1)
        g, h = example(start=100, game=4, winner=1, new_winner=2)
        for doc in (e, f, g, h):
            for r in doc["rows"]:
                r["victories_off"] = ["diplomatic", "religious"]
        b["rows"].reverse()
        result = self.run_pairs((a, b), (c, d), (e, f), (g, h))
        self.assertEqual((4, 1), (result["games"], result["original_on"]))
        self.assertEqual((1, 2), (result["wins_off"], result["wins_on"]))
        self.assertEqual((2, 1), (result["gained"], result["lost"]))
        self.assertEqual(25, result["win_change_pp"])
        self.assertEqual(6.25, result["score_share_change_pp"]["mean"])
        self.assertEqual(-4.5, result["turn_change"]["mean"])
        self.assertAlmostEqual(4.5, result["turn_change"]["paired_se"])
        self.assertEqual({"none": 2, "diplomatic+religious": 2}, result["victories_off"])

    def test_gzipped_stream_matches_original_replays_on_out_of_order_workers(self):
        a, b = example()
        c, _ = example(game=0)
        e, f = example(start=100, game=1)
        archive = self.write("batch.jsonl.gz", a["header"], *a["rows"], *c["rows"],
                             e["header"], *reversed(e["rows"]))
        paths = [self.write("second", f), self.write("first.gz", b)]
        out = io.StringIO()
        with redirect_stdout(out):
            tool.main(["--original", str(archive), *map(str, paths)])
        self.assertEqual(self.run_pairs((a, b), (e, f)), json.loads(out.getvalue()))

    def test_no_discordance_and_a_rotating_rival(self):
        a, b = example(winner=1, new_winner=1)
        for doc in (a, b):
            doc["header"].update(rival_chairs=1, rivals="firaxis-mix")
            doc["header"]["batch"]["target_seats"] = 10
            doc["rows"][2].update(kind="rival", rival_mix="random", player_target="")
        result = self.run_pairs((a, b))
        self.assertEqual(1, result["exact_p_two_sided"])
        self.assertIsNone(result["turn_change"]["paired_se"])
        for doc in (a, b):
            doc["rows"][2].update(rival_mix="legacy", genome="")
        self.assertEqual(result, self.run_pairs((a, b)))
        b["flip"]["seat"] = 2
        with self.assertRaisesRegex(ValueError, "measured"):
            self.run_pairs((a, b))

    def test_plan_catches_a_missing_file_even_when_all_supplied_pairs_are_valid(self):
        a, b = example()
        archive, flip = [self.write("a", a)], [self.write("b", b)]
        plan = {"gene": "b", "seats": [[22, 0]]}
        self.assertEqual(self.run_pairs((a, b)), tool.report(*tool.pairs(archive, flip, plan)))
        for changes in (dict(seats=[]), dict(gene="a"), dict(seats=[[22, 0], [20, 1]]),
                        dict(seats=[[22, 1]]), dict(seats=[[22, 0], [22, 0]])):
            with self.subTest(changes=changes), self.assertRaisesRegex(ValueError, "plan"):
                tool.pairs(archive, flip, {**plan, **changes})

    def test_mcnemar_two_tails_use_only_gained_and_lost_games(self):
        self.assertEqual(1.0, tool.exact(0, 0))
        self.assertEqual(1.0, tool.exact(3, 3))
        self.assertEqual(0.03125, tool.exact(6, 0))
        self.assertEqual(0.125, tool.exact(1, 6))
        self.assertAlmostEqual(tool.exact(66, 14), 3.136541e-9, delta=1e-13)

    def test_reject_incompatible_assignments_and_outcomes(self):
        mutations = [
            lambda d: d.update(seed=19),
            lambda d: d.update(game=0),
            lambda d: d.update(batch_games=10),
            lambda d: d["header"].update(width=72),
            lambda d: d["header"].update(genes=["c", "b", "a", "c-2"]),
            lambda d: d["header"]["build"].update(binary_sha256="e" * 64),
            lambda d: d["header"]["batch"].update(seed_last=100),
            lambda d: d["header"].update(contested_field="science"),
            lambda d: d["rows"].pop(),
            lambda d: d["rows"][0].update(seat=1),
            lambda d: d["rows"][0].update(civ="England"),
            lambda d: d["rows"][1].update(player_target="civvis"),
            lambda d: d["rows"][2].update(difficulty="deity"),
            lambda d: d["rows"][1].update(kind="rival"),
            lambda d: d["rows"][2].update(genome="0000"),
            lambda d: d["rows"][0].update(genome="1100"),
            lambda d: d["rows"][1].update(genome="000x"),
            lambda d: d["rows"][1].update(seed=2),
            lambda d: d["rows"][2].update(winner=2, win=True),
            lambda d: d["rows"][1].update(win=not d["rows"][1]["win"]),
            lambda d: d["rows"][1].update(turn=23),
            lambda d: d["rows"][2].update(score_share=float("nan")),
            lambda d: [r.update(victories_off=["religious"]) for r in d["rows"]],
        ]
        for i, mutate in enumerate(mutations):
            for side in (0, 1):
                a, b = example()
                mutate((a, b)[side])
                with self.subTest(i=i, side=side), self.assertRaises(ValueError):
                    self.run_pairs((a, b))

    def test_changes_must_describe_exactly_one_permitted_bit(self):
        for m in (dict(tag="c"), dict(tag="missing"), dict(seat=True), dict(seat=3),
                  dict(before=0), dict(before=True, after=False), dict(after=False), dict(after=1)):
            a, b = example()
            b["flip"].update(m)
            with self.subTest(m=m), self.assertRaises(ValueError):
                self.run_pairs((a, b))

    def test_mixed_trials_and_duplicate_seeds_are_errors(self):
        a, b = example()
        c, d = example(start=100)
        with self.assertRaisesRegex(ValueError, "more than one"):
            self.run_pairs((a, b), (a, b))
        d["flip"]["tag"] = "a"
        with self.assertRaisesRegex(ValueError, "multiple genes"):
            self.run_pairs((a, b), (c, d))
        d["flip"]["tag"] = "b"
        for doc in (c, d):
            doc["header"].update(width=91)
        with self.assertRaisesRegex(ValueError, "settings"):
            self.run_pairs((a, b), (c, d))

    def test_missing_duplicate_and_split_originals_fail_without_a_result(self):
        a, b = example()
        h, r = a["header"], a["rows"]
        flip = self.write("flip", b)
        for records in ((h,), (h, *r[:-1]), (h, *r, *r), (h, r[0], h, *r[1:]), (b,), (r[0],)):
            path = self.write("source", *records)
            out = io.StringIO()
            with redirect_stdout(out), redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                tool.main(["--original", str(path), str(flip)])
            self.assertEqual("", out.getvalue())


if __name__ == "__main__":
    unittest.main()
