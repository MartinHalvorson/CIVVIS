"""Check the matched strategy ladder's seat assignments and game accounting."""
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import race_ladder as ladder  # noqa: E402


class RaceLadderTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        (self.root / "plan.json").write_text(json.dumps(
            dict(start=12, games=1, commit="version", trial="focused")))
        for lane in ladder.LANES:
            for arm in ("base", "trial"):
                won = arm == "trial"
                victory = "score" if lane == "culture" else lane
                manifest = dict(label=arm, victory=lane, hash=arm, refused=[])
                (self.root / f"{arm}-{lane}.json").write_text(json.dumps(manifest))
                for level in ladder.LEVELS:
                    result = dict(ours=won, victory=victory, seat=0 if won else 1,
                                  turn=200, our_alive=True, our_culture={"percent": 80})
                    row = dict(seed=12, seat=0, civs=list("ABCDEF"), commit="version",
                               arm=manifest, field={"name": "calibrated"}, play_on=False,
                               shape="6p Continents 74x46 cs9 online 250", difficulty=level,
                               barbarians=level, victories=ladder.VICTORIES, won=won,
                               won_science=won and victory == "science", won_culture=False,
                               first_victory=result, turn_end=200, eliminated=False,
                               milestones={}, marks={})
                    (self.root / f"{arm}-{lane}-{level}.jsonl").write_text(json.dumps(row))

    def test_target_wins_are_distinct_from_score_and_five_opponents_share_each_level(self):
        with patch.object(ladder.elo_page, "fit_tables", wraps=ladder.elo_page.fit_tables) as fit:
            result = ladder.report(self.root)
        tables, anchor = fit.call_args.args
        self.assertEqual(anchor, ("level", "prince"))
        self.assertEqual(len(tables), 20)
        self.assertTrue(all([n for _, n in seats] == [1, 5] for seats, _ in tables))
        elo = result["simulated_elo"]
        self.assertEqual(elo["level-prince"], 1000)
        self.assertGreater(elo["trial-science"], elo["base-science"])
        culture = result["cells"]["culture"]["deity"]["outcomes"]
        self.assertEqual(culture["won"]["gained"], 1)
        self.assertEqual(culture["won_culture"]["gained"], 0)

    def test_rejects_wrong_race_or_unmatched_rows(self):
        path = self.root / "trial-science-immortal.jsonl"
        good = json.loads(path.read_text())
        for change in (dict(seed=13), dict(commit="different"), dict(difficulty="deity"),
                       dict(victories=ladder.VICTORIES + ",religious"),
                       dict(victories=ladder.VICTORIES + ",diplomatic"),
                       dict(civs=list("CBADEF")), dict(play_on=True),
                       dict(arm=dict(good["arm"], hash="different")),
                       dict(first_victory=None, turn_end=100, won=False, won_science=False)):
            with self.subTest(change=change):
                path.write_text(json.dumps(dict(good, **change)))
                with self.assertRaises(ValueError):
                    ladder.report(self.root)

    def test_missing_seed_on_both_sides_is_still_incomplete(self):
        path = self.root / "plan.json"
        path.write_text(json.dumps(dict(json.loads(path.read_text()), games=2)))
        with self.assertRaises(ValueError):
            ladder.report(self.root)

    def test_profiles_do_not_inherit_the_live_overrides(self):
        self.assertEqual(ladder.settings("science", "recommended"), [])
        self.assertEqual(ladder.settings("culture", "recommended"),
                         ladder.settings("culture", "focused"))
        for lane in ladder.LANES:
            self.assertEqual(ladder.settings(lane, "deployment"), [])
            focus = ladder.settings(lane, "focused")
            self.assertTrue(focus)
            self.assertLess(len(focus), len(ladder.settings(lane, "live")))
            self.assertTrue(any(tag.startswith(lane + "-") for tag in focus))

    def test_never_appends_games_to_an_existing_directory(self):
        with self.assertRaises(FileExistsError):
            ladder.play(self.root, "focused", 12, 1, 1)


if __name__ == "__main__":
    unittest.main()
