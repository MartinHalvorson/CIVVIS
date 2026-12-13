"""Checks on pregame controls with independent assignments and shared map outcomes."""
from contextlib import redirect_stdout
import gzip
import io
import json
import math
from pathlib import Path
import tempfile
import unittest

import gene_assignment_control as control


def worker(first, training=False, count=120):
    tags = ["policy", "other", "v1", "v2"]
    head = dict(kind="header", design="independent", players=3, all_seats=True,
                rivals="", contested_field="", turns=250, start_seed=first,
                build=dict(binary_sha256=("a" if training else "b") * 64, genes_sha256="c" * 64),
                genes=tags, screened=tags.copy(), families=[tags[2:]], prior=[0.5, 1/3, 0.5, 0.5],
                batch=dict(seed_first=first, seed_last=first + count - 1, target_games=count,
                           target_seats=3 * count))
    records = [head]
    for j in range(count):
        signal = j % 3
        winner = signal if training or j % 5 else (signal + 1) % 3
        for i in range(3):
            treated = i == signal if training else (i + j // 4) % 2 == 1
            bits = (treated, i == signal, i == 0, i != 0)
            records.append(dict(kind="game", seed=first + j, game=j, seat=i, civ="c" + str(i),
                                player_target="religion" if i == 2 else "score", difficulty="prince",
                                victories_off=["diplomatic"] if j % 2 else [],
                                genome="".join(str(int(b)) for b in bits),
                                winner=winner, victory="science", win=winner == i,
                                score_share=0.6 if winner == i else 0.2, turn=200))
    return records


class Comparison(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.earlier = self.write(worker(100, True), "train.gz")
        self.later = self.write(worker(500))

    def write(self, rows, name="fresh"):
        path = self.root / name
        data = "".join(json.dumps(row) + "\n" for row in rows).encode()
        path.write_bytes(gzip.compress(data) if name.endswith(".gz") else data)
        return path

    def run_test(self, **options):
        return control.compare([self.earlier], [self.later], options.pop("gene", "policy"), **options)

    def test_raw_se_clusters_seats_on_the_same_map(self):
        out = self.run_test()
        self.assertEqual(set(out["predictors"]), {"other"})
        self.assertEqual(out["evaluation_min_seed"], 220)
        self.assertGreater(out["variance_ratio"], 1)
        rows = worker(500)[1:]
        arms = [[r for r in rows if r["genome"][0] == bit] for bit in "01"]
        mean = [sum(r["win"] for r in a)/len(a) for a in arms]
        scores = []
        for j in range(120):
            value = 0
            for r in rows[j*3:j*3+3]:
                k = int(r["genome"][0])
                value += (2*k-1) * (r["win"] - mean[k]) / len(arms[k])
            scores.append(value)
        self.assertAlmostEqual(out["raw"]["change_pp"], 100 * (mean[1] - mean[0]))
        self.assertAlmostEqual(out["raw"]["se_pp"], 100 * math.sqrt(sum(v*v for v in scores) * 120/119))

    def test_prediction_is_blind_to_the_tested_bit_and_new_outcomes(self):
        h, earlier, _ = control.screen([self.earlier], "win")
        _, later, _ = control.screen([self.later], "win")
        model = control.Forecast(h, earlier, "policy")
        self.assertEqual(set(model.effects), {"other"})
        cols = [(1, model.effects["other"])]
        game = later[10]
        p = model.predict(game, cols)
        self.assertAlmostEqual(sum(p), 1)
        changed = [s._replace(genome=str(1-int(s.genome[0])) + s.genome[1:],
                              value=1-s.value) for s in game]
        self.assertEqual(model.predict(changed, cols), p)
        # Swapping which seat drew the predictor does change the forecast.
        other = [s._replace(genome=s.genome[0] + str(int(i == 2)) + s.genome[2:])
                 for i, s in enumerate(game)]
        self.assertGreater(model.predict(other, cols)[2], p[2])

    def test_remap_columns_by_tag_and_allow_an_unseen_civilization(self):
        fresh = worker(500)
        fresh[1]["civ"] = "new"
        self.write(fresh)
        before = self.run_test(metric="score_share")
        for name in ("genes", "prior"):
            seq = fresh[0][name]
            seq[0], seq[1] = seq[1], seq[0]
        for row in fresh[1:]:
            bits = row["genome"]
            row["genome"] = bits[1] + bits[0] + bits[2:]
        self.write(fresh)
        self.assertEqual(before, self.run_test(metric="score_share"))

    def test_preplay_filters_and_alternative_versions(self):
        out = self.run_test(target="religious", mask="diplomatic", requires=["v1,v2"])
        self.assertEqual(out["eligible_games"], 60)
        self.assertEqual(out["raw"]["on"] + out["raw"]["off"], 60)

    def test_partial_files_may_interleave_complete_workers(self):
        a, b = worker(300), worker(500)
        rows = [a[0], b[0]]
        for x, y in zip(a[1:181], b[1:181]):
            rows.extend([y, x])
        self.write(rows)
        self.assertEqual(self.run_test()["evaluation_games"], 120)

    def test_unused_training_tail_is_reserved(self):
        self.earlier = self.write(worker(400, True)[:91], "train")
        with self.assertRaisesRegex(ValueError, "overlap"):
            self.run_test()

    def test_unknown_fixed_and_versioned_draws_are_ineligible(self):
        for tag in ("missing", "v1", "v2"):
            with self.assertRaisesRegex(ValueError, "singleton"):
                self.run_test(gene=tag)
        with self.assertRaisesRegex(ValueError, "own prerequisite"):
            self.run_test(requires=["policy"])
        fresh = worker(500)
        fresh[0]["prior"][0] = 1.0
        self.write(fresh)
        with self.assertRaisesRegex(ValueError, "singleton"):
            self.run_test()

    def test_invalid_samples_cannot_produce_an_estimate(self):
        for key, value in (("turn", 251), ("seat", 1), ("victory", "diplomatic"), ("genome", "01")):
            rows = worker(500)
            rows[4][key] = value
            self.write(rows)
            with self.subTest(key=key), self.assertRaises(ValueError):
                self.run_test()
        for rows in (worker(500)[:-1], worker(500) + worker(500)[1:4],
                     worker(500) + worker(601), worker(500) + worker(700, True)):
            self.write(rows)
            with self.assertRaises(ValueError):
                self.run_test()

    def test_constant_outcomes_cannot_appear_precise(self):
        rows = worker(500)
        for row in rows[1:]:
            row["genome"] = str(int(row["win"])) + row["genome"][1:]
        self.write(rows)
        with self.assertRaisesRegex(ValueError, "variation"):
            self.run_test()

    def test_cli_reads_full_screen(self):
        text = io.StringIO()
        with redirect_stdout(text):
            control.main(["--gene", "policy", "--train", str(self.earlier), str(self.later)])
        result = json.loads(text.getvalue())
        self.assertEqual(result["training_games"], 120)
        self.assertEqual(result["evaluation_games"], 120)
        self.assertEqual(result["raw"]["on"], 180)


if __name__ == "__main__":
    unittest.main()
