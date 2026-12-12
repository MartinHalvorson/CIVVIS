"""Paired independent screens keep the same game, opponents and switches."""
from contextlib import redirect_stderr, redirect_stdout
import gzip
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))

import gene_revision as revision  # noqa: E402


def screen(new=False, deployment=False):
    header = dict(
        kind="header", players=4, design="independent", all_seats=True,
        genes=["other", "test"], screened=[] if deployment else ["test"],
        prior=[1, 0 if deployment else 0.5], deployment_genome=deployment,
        start_seed=10, batch=dict(target_games=4, target_seats=16, seed_first=10, seed_last=13),
        build=dict(commit=("a" if new else "b") * 40, dirty=False,
                   binary_sha256=("c" if new else "d") * 64, genes_sha256="e" * 64),
    )
    rows = []
    # First two maps split 2-2, last two have no within-map contrasts.
    for game, on in enumerate((2, 2, 0, 4)):
        winner = 0 if game or (new and not deployment) else 3
        for seat in range(4):
            enabled = seat < on and not deployment
            rows.append(dict(
                kind="game", game=game, seed=10+game, seat=seat, difficulty="prince",
                genome="11" if enabled else "10", civ=str(seat), player_target="culture",
                victories_off=["diplomatic"] if game % 2 else [],
                win=winner == seat, winner=winner, victory="culture", turn=120,
                trajectory=[dict(turn=100, science=20 + int(new and enabled))],
                cpu_secs=14 if new else 12, secs=34 if new else 30,
            ))
    return [header, *rows]


class GeneRevision(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.old = Path(temporary.name) / "old.jsonl"
        self.new = Path(temporary.name) / "new.jsonl.gz"

    def write(self, old, new):
        for path, rows, opener in [(self.old, old, open), (self.new, new, gzip.open)]:
            with opener(path, "wt", encoding="utf-8") as stream:
                for row in rows:
                    print(json.dumps(row), file=stream)

    def test_win_difference_and_error_use_paired_maps_even_when_reordered(self):
        new = screen(True)
        self.write(screen(), [new[0], *reversed(new[1:])])
        result = revision.compare(self.old, self.new)
        self.assertEqual(result["informative"], 2)
        self.assertEqual(result["all_on"], 1)
        self.assertEqual(result["all_off"], 1)
        self.assertEqual(result["changed"], 3)
        self.assertEqual(result["contrast"], dict(before=0, after=50, change=50, paired_se=50))
        with redirect_stdout(io.StringIO()) as stream:
            revision.main([str(self.old), str(self.new), "--json"])
        self.assertEqual(json.loads(stream.getvalue()), result)

    def test_mixed_map_sizes_use_the_within_map_slope(self):
        # 1 on and 3 off vs 2 and 2, with wins moving in opposite directions.
        old, new = screen(), screen(True)
        for batch in (old, new):
            batch[2]["genome"] = "10"
        for row in new[5:9]:
            row.update(winner=3, win=row["seat"] == 3)
        self.write(old, new)
        fit = revision.compare(self.old, self.new)["contrast"]
        self.assertAlmostEqual(fit["before"], 100/7)
        self.assertAlmostEqual(fit["after"], 100/7)
        self.assertAlmostEqual(fit["change"], 0)
        self.assertAlmostEqual(fit["paired_se"], 800/7)

    def test_checkpoint_needs_both_games_and_every_seat(self):
        new = screen(True)
        new[2]["trajectory"] = []
        self.write(screen(), new)
        result = revision.compare(self.old, self.new, "science", 100)
        self.assertEqual(result["informative"], 1)
        self.assertEqual(result["missing_checkpoint"], 1)
        self.assertEqual(result["contrast"], dict(before=0, after=1, change=1, paired_se=None))
        with self.assertRaisesRegex(ValueError, "no mixed pairs"):
            revision.compare(self.old, self.new, "science", 150)

    def test_fail_closed_on_bad_or_different_draws(self):
        for edit in (
            lambda z: z.pop(), lambda z: z.append(z[3]), lambda z: z.append(z[0]),
            lambda z: z[0].update(design="paired"), lambda z: z[0].update(all_seats=False),
            lambda z: z[0]["batch"].update(target_games=40), lambda z: z[0].update(prior=[.2, .5]),
            lambda z: z[0].update(prior=[1, .25]), lambda z: z[0].update(genes=["test", "test"]),
            lambda z: z[0]["build"].update(genes_sha256="f"*64),
            lambda z: z[0]["build"].update(dirty=True),
            lambda z: z[0]["build"].update(binary_sha256="d"*64),
            lambda z: z[1].update(genome="10"), lambda z: z[1].update(genome="01"),
            lambda z: z[1].update(seed=77), lambda z: z[1].update(civ="different"),
            lambda z: z[1].update(player_target="science"), lambda z: z[1].update(win=False),
            lambda z: z[1].update(victories_off=["religious"]),
        ):
            with self.subTest(edit=edit.__code__.co_firstlineno):
                new = screen(True)
                edit(new)
                self.write(screen(), new)
                with self.assertRaises(ValueError):
                    revision.compare(self.old, self.new)

    def test_deployment_controls_ignore_only_time(self):
        old, new = screen(deployment=True), screen(True, True)
        self.write(old, new)
        with self.assertRaisesRegex(ValueError, "deployment controls"):
            revision.compare(self.old, self.new)
        result = revision.compare(self.old, self.new, identical=True)
        self.assertEqual(result["changed"], 0)
        self.assertIsNone(result["contrast"])
        new[2]["trajectory"][0]["science"] += 1
        self.write(old, new)
        with self.assertRaisesRegex(ValueError, "control diverged"):
            revision.compare(self.old, self.new, identical=True)

    def test_all_off_leakage_fails_the_command(self):
        new = screen(True)
        new[9]["turn"] += 1
        for row in new[9:13]:
            row["turn"] = new[9]["turn"]
        self.write(screen(), new)
        with redirect_stderr(io.StringIO()) as err, self.assertRaises(SystemExit):
            revision.main([str(self.old), str(self.new)])
        self.assertIn("control diverged at seed 12", err.getvalue())

    def test_uniform_maps_give_no_estimate(self):
        old, new = screen(), screen(True)
        for batch in (old, new):
            for row in batch[1:]:
                row["genome"] = "11"
        self.write(old, new)
        result = revision.compare(self.old, self.new)
        self.assertEqual(result["informative"], 0)
        self.assertIsNone(result["contrast"])
        with self.assertRaisesRegex(ValueError, "control diverged"):
            revision.compare(self.old, self.new, identical=True)

    def test_no_change_is_explicit_and_cannot_be_priced_as_speed(self):
        self.write(screen(), [screen(True)[0], *screen()[1:]])
        with redirect_stdout(io.StringIO()) as stream:
            revision.main([str(self.old), str(self.new)])
        self.assertIn("No recorded gameplay changed", stream.getvalue())
        with self.assertRaisesRegex(ValueError, "seat outcome"):
            revision.compare(self.old, self.new, "cpu_secs")


if __name__ == "__main__":
    unittest.main()
