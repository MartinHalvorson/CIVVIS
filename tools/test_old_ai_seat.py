"""An old AI in the measured seat: the source it is made of, and what `read` says."""

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import old_ai_seat


def game(seed, **over):
    row = {"kind": "game", "seed": seed, "win": False, "alive": True, "victory": "science", "turn": 170,
           "cities": 3, "cities_lost": 2, "units_lost": 20, "units_killed": 30, "techs_150": 22, "score_share": 0.1}
    return {**row, **over}


class TheSource(unittest.TestCase):
    def test_every_way_the_ai_names_itself_is_renamed(self):
        for before, after in (
            ("use crate::ai::Ai;", "use crate::ai_old::Ai;"),
            ("use crate::ai;", "use crate::ai_old as ai;"),
            ("pub(in crate::ai) fn a()", "pub(in crate::ai_old) fn a()"),
            ("use crate::{ai::Ai, game::Game};", "use crate::{ai_old::Ai, game::Game};"),
            ('include_str!("../docs/gene_ledger.json")', 'include_str!("../docs/gene_ledger_old.json")'),
        ):
            self.assertEqual(old_ai_seat.renamed(before), after)

    def test_a_name_that_only_starts_alike_is_left_alone(self):
        self.assertEqual(old_ai_seat.renamed("crate::aim::shot(); crate::air::lift()"),
                         "crate::aim::shot(); crate::air::lift()")

    def test_today_s_source_still_has_each_place_the_seat_is_hooked_in_at(self):
        for path, _, _, text in old_ai_seat.HOOKS:
            source = (old_ai_seat.REPO / path).read_text("utf-8")
            self.assertEqual(old_ai_seat.hooked(path, source).count(text), 1, path)

    def test_a_place_that_is_gone_stops_it_and_says_which(self):
        with self.assertRaises(SystemExit) as stopped:
            old_ai_seat.hooked("src/lib.rs", "pub mod game;\n")
        self.assertIn("src/lib.rs has 0", str(stopped.exception))

    def test_every_goal_gets_the_live_genes_and_what_its_own_list_adds(self):
        for goal in old_ai_seat.LANES:
            genes = old_ai_seat.live_genes(old_ai_seat.REPO, goal)
            forced = old_ai_seat.lane_force.parse((old_ai_seat.REPO / "deploy/live-force-on.txt").read_text("utf-8"))
            self.assertLessEqual(set(forced), set(genes), goal)
            self.assertEqual(len(genes), len(set(genes)), goal)


class TheGames(unittest.TestCase):
    def test_both_arms_play_the_same_maps_for_one_goal(self):
        args = old_ai_seat.plan("diplomatic", 400, 7, Path("rows.jsonl"), Path("genome.txt"))
        said = dict(zip(args, args[1:]))
        self.assertEqual([said[flag] for flag in ("--target-mix", "--games", "--start-seed")], ["diplomatic", "400", "7"])
        self.assertEqual(args.count("--target-mix"), 1)

    def test_the_new_arm_is_the_commit_the_worktree_was_made_from(self):
        answers = {"status": "", "rev-parse": "0ld", "log": "new1"}
        with tempfile.TemporaryDirectory() as folder, \
                mock.patch.object(old_ai_seat, "git", lambda *args, tree=None: answers[args[0]]), \
                mock.patch.object(old_ai_seat, "files_of"), \
                mock.patch.object(old_ai_seat, "live_genes", return_value=["a", "b"]), \
                mock.patch.object(old_ai_seat, "read", return_value=0), \
                mock.patch.object(old_ai_seat.hosted_games, "play_all") as played:
            old_ai_seat.play(Path(folder), "diplomatic", 40, 7, Path(folder) / "rows")
        arms = {Path(call.args[0][0][call.args[0][0].index("--out") + 1]).stem: call.kwargs["commit"]
                for call in played.call_args_list}
        self.assertEqual(arms, {"old": "0ld", "new": "new1"})

    def test_changes_nobody_committed_are_not_played(self):
        with mock.patch.object(old_ai_seat, "git", return_value=" M src/lib.rs"), self.assertRaises(SystemExit):
            old_ai_seat.play(Path("."), "diplomatic", 40, 7, Path("rows"))


class TheReading(unittest.TestCase):
    def said(self, old, new):
        with tempfile.TemporaryDirectory() as folder:
            paths = [Path(folder) / name for name in ("old", "new")]
            for path, rows in zip(paths, (old, new)):
                path.write_text("".join(json.dumps(row) + "\n" for row in [{"kind": "header"}, *rows]))
            heard = io.StringIO()
            with contextlib.redirect_stdout(heard):
                old_ai_seat.read(*paths)
        return heard.getvalue()

    def test_two_equal_arms_are_told_so(self):
        rows = [game(seed) for seed in range(5)]
        self.assertIn("5 maps, 5 came out the same", self.said(rows, rows))

    def test_the_wins_are_compared_on_the_maps_both_played(self):
        old = [game(seed) for seed in range(6)]
        new = [game(seed, win=seed < 3, victory="diplomatic" if seed < 3 else "science") for seed in range(1, 9)]
        said = self.said(old, new)
        self.assertIn("5 maps, 3 came out the same", said)
        self.assertRegex(said, r"games won, % +5 +0\.00 +40\.00 +\+1\.6")

    def test_rivals_rows_are_not_games(self):
        rows = [game(1), game(1, kind="rival", win=True)]
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "rows"
            path.write_text("\n".join(map(json.dumps, rows)))
            self.assertEqual(old_ai_seat.games_in(path)[1]["win"], False)

    def test_files_without_a_shared_map_are_refused(self):
        with self.assertRaises(SystemExit):
            self.said([game(1)], [game(2)])


if __name__ == "__main__":
    unittest.main()
