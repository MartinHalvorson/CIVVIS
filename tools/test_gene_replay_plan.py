"""A replay sample is balanced over assignments and blind to outcomes."""
from contextlib import redirect_stderr, redirect_stdout
import copy
import gzip
import hashlib
import io
from itertools import product
import json
from pathlib import Path
import tempfile
import unittest

import gene_replay_pairs as pairs
import gene_replay_plan as plan


def worker(start):
    header = dict(kind="header", design="independent", all_seats=True, contested_field="",
                  players=3, start_seed=start, turns=250, rivals="", victory_mask="cycle:none,diplomatic",
                  victory_mask_games={"none": 6, "diplomatic": 6},
                  build=dict(binary_sha256="b" * 64, genes_sha256="a" * 64),
                  genes=["a", "b", "c", "c-2"], families=[["c", "c-2"]], prior=[0.25] * 4,
                  batch=dict(seed_first=start, seed_last=start + 11, target_games=12, target_seats=36))
    rows = [dict(kind="game", game=g, seed=start + g, seat=i, civ=c, player_target="culture",
                 genome="1010" if i == 0 else "1101", difficulty="prince",
                 victories_off=["diplomatic"] if (start + g) % 2 else [],
                 score_share=1/3, victory="science", turn=200, win=i == 1, winner=1)
            for g in range(12) for i, c in enumerate(["Rome", "France", "China"])]
    return header, rows


class TestReplayPlan(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.h, self.rows = worker(100)

    def put(self, *rows, name="worker.jsonl"):
        path = self.root / name
        output = "".join(json.dumps(row) + "\n" for row in rows).encode()
        path.write_bytes(gzip.compress(output) if path.suffix == ".gz" else output)
        return path

    def select(self, *paths, gene="b", target="culture", requires=(), count=1, salt="trial"):
        return plan.select(paths, gene, target, list(requires), count, salt)

    def test_order_ignores_outcomes_and_retains_the_full_assignment(self):
        h, rows = worker(120)
        one = self.put(self.h, *self.rows)
        two = self.put(h, *rows, name="second.jsonl.gz")
        expected = self.select(one, two, count=3)
        for r in self.rows + rows:
            for k in ("turn", "score_share", "victory", "winner", "win"):
                del r[k]
        merged = self.put(h, *reversed(rows), self.h, *reversed(self.rows), name="merged.gz")
        self.assertEqual(expected, self.select(merged, count=3))
        self.assertEqual(len({s for s, i in expected["seats"]}), 18)
        for mask, i in product(range(2), range(3)):
            self.assertEqual(sum(s % 2 == mask and j == i for s, j in expected["seats"]), 3)
        self.assertEqual([w["start_seed"] for w in expected["workers"]], [100, 120])
        for r in self.rows + rows:
            r["genome"] = "1" + str(1-int(r["genome"][1])) + r["genome"][2:]
        toggled = self.select(self.put(h, *rows, self.h, *self.rows), count=3)
        self.assertEqual(expected["seats"], toggled["seats"])
        self.assertNotEqual(expected["draws_sha256"], toggled["draws_sha256"])

    def test_rank_and_requirements(self):
        # Only one eligible seat per map. Each requirement independently
        # removes the other seats from four maps.
        for row in self.rows:
            if row["game"] % 3 != row["seat"]:
                if row["game"] < 4:
                    row["player_target"] = "score"
                elif row["game"] < 8:
                    row["genome"] = "0010"
                else:
                    row["genome"] = "1000"
        path = self.put(self.h, *self.rows)
        data = self.select(path, requires=["a", "c,c-2"], count=2)
        self.assertEqual(data["selector"]["eligible_seats"], 12)
        self.assertEqual(sorted(data["seats"]), [[100+g, g % 3] for g in range(12)])
        self.assertEqual(data["seats"][0], min(data["seats"], key=lambda v:
                         hashlib.sha256(f"trial|{v[0]}|{v[1]}".encode()).digest()))

    def test_interleaved_headers_and_equal_worker_indices_resolve_by_seed(self):
        other, second = worker(120)
        first = self.put(self.h, *self.rows, name="first")
        last = self.put(other, *second, name="second")
        interleaved = [r for both in zip(self.rows, second) for r in both]
        archive = self.put(self.h, other, *interleaved, name="combined.gz")
        self.assertEqual(self.select(first, last, count=4), self.select(archive, count=4))
        grouped = list(pairs.original_rows([archive], {100, 120}))
        self.assertEqual([h["start_seed"] for h, seed, rows in grouped], [100, 120]*3)
        for header, seed, rows in grouped:
            self.assertEqual(seed, rows[0]["seed"])
            self.assertEqual(seed, header["start_seed"] + rows[0]["game"])
        with self.assertRaisesRegex(ValueError, "no matching worker"):
            self.select(self.put(other, *self.rows))

    def test_a_later_seat_can_use_the_only_shared_map(self):
        left, right = ("none", 0), ("none", 1)
        candidates = [(1, 20, left), (2, 20, right), (3, 21, left)]
        self.assertEqual(plan.balanced(candidates, [left, right], 1), [[20, 1], [21, 0]])

    def test_no_rival_is_selected(self):
        self.h.update(rivals="random", rival_chairs=1)
        self.h["batch"]["target_seats"] = 24
        for row in self.rows:
            if row["game"] % 3 == row["seat"]:
                row.update(kind="rival", rival_mix="random")
        data = self.select(self.put(self.h, *self.rows))
        self.assertEqual(data["selector"]["eligible_seats"], 24)
        self.assertTrue(all((seed-100) % 3 != seat for seed, seat in data["seats"]))

    def test_does_not_silently_reduce_the_quota_or_condition_on_the_treatment(self):
        p = self.put(self.h, *self.rows)
        for kwargs in [dict(count=0), dict(count=3), dict(gene="c"), dict(gene="unknown"),
                       dict(requires=["missing"]), dict(requires=["b,c"]), dict(target="score")]:
            with self.subTest(**kwargs), self.assertRaises(ValueError):
                self.select(p, **kwargs)
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.select(p, p)

    def test_bad_worker_or_assignment(self):
        second, other = worker(120)
        second["build"]["binary_sha256"] = "c" * 64
        bad_mask = dict(self.rows[0], victories_off=["diplomatic"])
        bad_game = dict(self.rows[0], game=12, seed=112)
        bad_bit = dict(self.rows[0], genome="111x")
        overlap, rest = worker(110)
        for data in [[self.h, *self.rows, second, *other], [self.h, *self.rows[:-1]],
                     [self.h, *self.rows[:15], overlap, *rest], [self.h, bad_game],
                     [self.h, bad_mask, *self.rows[1:]], [self.h, bad_bit, *self.rows[1:]],
                     [self.h, self.rows[0], *self.rows], [self.h], self.rows]:
            with self.assertRaises(ValueError):
                self.select(self.put(*data))

    def test_cli_and_comparison_bind_the_plan_to_the_actual_draws(self):
        path = self.put(self.h, *self.rows)
        args = ["--original", str(path), "--gene", "b", "--per-cell", "1", "--salt", "trial",
                "--target", "culture", "--requires", "a"]
        out = io.StringIO()
        with redirect_stdout(out):
            plan.main(args)
        data = json.loads(out.getvalue())
        flips = []
        for seed, seat in data["seats"]:
            rows = [copy.copy(r) for r in self.rows if r["seed"] == seed]
            bits = rows[seat]["genome"]
            prior = bits[1] == "1"
            rows[seat]["genome"] = bits[0] + str(int(not prior)) + bits[2:]
            doc = dict(kind="gene_screen_replay_flip", header=self.h, game=seed-100, seed=seed,
                       rows=rows, batch_games=12, flip=dict(seat=seat, tag="b", before=prior, after=not prior))
            flips.append(self.put(doc, name=f"{seed}.json"))
        self.assertEqual(len(pairs.pairs([path], flips, data)[2]), 6)
        other, second = worker(120)
        combined = self.put(self.h, other, *second, *self.rows, name="cutoff.gz")
        self.assertEqual(pairs.pairs([path], flips, data), pairs.pairs([combined], flips, data))
        # Changing an outcome leaves the planned assignments intact.
        self.rows[0]["turn"] = self.rows[1]["turn"] = self.rows[2]["turn"] = 190
        self.assertEqual(self.select(self.put(self.h, *self.rows), requires=["a"]), data)
        self.assertEqual(len(pairs.pairs([path], flips, data)[2]), 6)
        missing = dict(data)
        del missing["draws_sha256"]
        with self.assertRaisesRegex(ValueError, "saved plan"):
            pairs.pairs([path], flips, missing)
        data["selector"]["target"] = "score"
        with self.assertRaisesRegex(ValueError, "saved plan"):
            pairs.pairs([path], flips, data)
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            plan.main(args + ["--requires", "b"])


if __name__ == "__main__":
    unittest.main()
