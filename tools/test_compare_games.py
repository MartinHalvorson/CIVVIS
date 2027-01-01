#!/usr/bin/env python3
"""`compare_games.py` sees a changed game, and says when it proved nothing."""

from __future__ import annotations

import contextlib
import io
import json
import os
import tempfile
import unittest
from pathlib import Path

import compare_games

# Each test executable reports the requested seed and seats as gene_screen does.
TABLE = r'''
previous=
for value in "$@"; do
  case "$previous" in
    --start-seed) seed=$value ;;
    --players) players=$value ;;
  esac
  previous=$value
done
journal=rows.jsonl.journal.$seed.txt
write_game() {
  printf '{"kind":"header","start_seed":%s,"players":%s,%s}\n' "$seed" "$players" "$1"
  seat=0
  while [ "$seat" -lt "$players" ]; do
    printf '{"kind":"game","game":0,"seed":%s,"seat":%s,%s}\n' "$seed" "$seat" "$2"
    seat=$((seat + 1))
  done
}
'''


PLAYS = """
if [ "$1" = "--list" ]; then exit 0; fi
echo "build: {commit} (build-tree) · 833 genes sha 06 · binary sha {commit}ff"
echo "1 games (2 seats) in {secs}s (0.{secs} games/s)"
write_game '"build":{{"commit":"{commit}","dirty":false,"genes_sha256":"06","binary_sha256":"{commit}ff"}}' \
  '"won":true,"commit_lost":{lost},"secs":{secs}.5,"cpu_secs":{secs}.4e-1' > rows.jsonl
echo "t9 p0 Policies Slotted {card}" > $journal
"""

#: A build that lists the rules it carries, and plays only a fixed list of them:
#: the report counts its rules, the rows name them, and each seat's row writes
#: one `0` or `1` a rule.
CARRIES = """
if [ "$1" = "--list" ]; then
  echo "{count} genes (bit order) · default = the deployment genome"
{listed}
  exit 0
fi
case " $* " in *" --deployment-genome "*) ;; *) echo "this game drew its rules" >&2; exit 3;; esac
case " $* " in *" --p-on "*) echo "this game drew its rules" >&2; exit 3;; esac
echo "build: {commit} (build-tree) · {count} genes sha {commit}06 · binary sha {commit}ff"
echo "gene screen: 1 games · 0 of {count} genes screened"
write_game '"genes":[{names}],"prior":[{prior}],"families":[[{names}]],"build":{{"commit":"{commit}","genes_sha256":"{commit}06"}}' \
  '"genome":"{genome}","won":true' > rows.jsonl
echo "t9 p0 Policies Slotted {card}" > $journal
"""


class CompareGamesTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        games = compare_games.drawn_games(4, 1)
        self.lines = sum(4 + int(game[game.index("--players") + 1]) for game in games)
        first = games[0]
        self.journal = f"rows.jsonl.journal.{first[first.index('--journal') + 1]}.txt"

    def build(self, name: str, script: str) -> str:
        path = self.root / name
        path.write_text(f"#!/bin/sh\n{TABLE}\n{script}\n")
        path.chmod(0o755)
        return str(path)

    def plays(self, name: str, *, secs: int = 1, lost: int = 0, card: str = "bastions") -> str:
        return self.build(name, PLAYS.format(commit=f"c0{name}", secs=secs, lost=lost, card=card))

    def carries(self, name: str, rules: dict[str, str], *, card: str = "bastions") -> str:
        """A build that carries `rules`, each with the `0` or `1` its seat plays."""
        listed = "\n".join(
            f'  echo "{at:>3}  {rule}  {rule.replace("-", "_")}  universe:off stock:off default:off p:0.25"'
            for at, rule in enumerate(rules))
        return self.build(name, CARRIES.format(
            commit=f"c0{name}", count=len(rules), listed=listed, card=card,
            names=",".join(f'"{rule}"' for rule in rules),
            prior=",".join("0.5" for _ in rules), genome="".join(rules.values())))

    def compare(self, old: str, new: str, *options: str) -> tuple[int, str]:
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            status = compare_games.main([old, new, "--games", "4", *options])
        return status, said.getvalue()

    def test_two_builds_differ_by_their_clocks_and_their_names_only(self):
        status, said = self.compare(self.plays("a"), self.plays("b", secs=7),
                                    "--reach", "Slotted bastions", "--reach", "Slotted bastions")
        self.assertEqual(status, 0, said)
        self.assertIn(f"4 of 4 games played, {self.lines} lines: 0 differ", said)
        self.assertIn("Slotted bastions: in 4 games", said)

    def test_a_step_under_a_decision_is_only_compared_and_reached_on_request(self):
        def steps(name, left):
            script = PLAYS.format(commit=f"c0{name}", secs=1, lost=0, card="bastions")
            return self.build(name, script + f"""
case " $* " in *" --journal-detail "*)
    echo "t9 p0 Expansion · Settler advancing with its escort | {left} tiles remain" >> $journal
esac
""")

        old, same, changed = steps("a", 3), steps("b", 3), steps("c", 4)
        reason = "Settler advancing with its escort"
        status, said = self.compare(old, changed, "--reach", reason)
        self.assertEqual(status, 2, said)
        self.assertIn(f"{reason}: in 0 games", said)
        status, said = self.compare(old, same, "--journal-detail", "--reach", reason)
        self.assertEqual(status, 0, said)
        self.assertIn(f"{reason}: in 4 games", said)
        status, said = self.compare(old, changed, "--journal-detail")
        self.assertEqual(status, 1, said)
        self.assertIn("4 tiles remain", said)

    def test_only_the_two_city_yield_counters_may_change_in_the_report(self):
        def run(name, kept, derived, mode="kept", suffix="", journal=False):
            report = (f"city yields on the planning views ({mode}): "
                      f"{kept} answered from what a view kept, {derived} derived{suffix}")
            script = PLAYS.format(commit=f"c0{name}", secs=1, lost=0, card="bastions")
            destination = " >> $journal" if journal else ""
            return self.build(name, script + f'echo "{report}"{destination}\n')

        old = run("a", 603, 11387)
        status, said = self.compare(old, run("b", 571, 11244))
        self.assertEqual(status, 0, said)
        for options in ({"mode": "--no-kept-yields"}, {"suffix": ", 1 lost city"}):
            status, said = self.compare(old, run("b", 603, 11387, **options))
            self.assertEqual(status, 1, said)
            self.assertIn("in the report", said)
        status, said = self.compare(run("a", 603, 11387, journal=True),
                                    run("b", 571, 11244, journal=True))
        self.assertEqual(status, 1, said)
        self.assertIn(f"in {self.journal}", said)

    def test_a_changed_row_or_reason_is_shown_where_it_starts(self):
        old = self.plays("a")
        for changed, file, text in (({"lost": 3}, "rows.jsonl", '"commit_lost":3'),
                                    ({"card": "limes"}, self.journal, "Slotted limes")):
            status, said = self.compare(old, self.plays("b", **changed))
            self.assertEqual(status, 1, said)
            self.assertIn(f"in {file}\n", said)
            self.assertIn(text, said)
            self.assertIn("4 differ", said)
            expected = ["DIFFERENT " + " ".join(options) for options in compare_games.drawn_games(4, 1)]
            self.assertEqual([line for line in said.splitlines() if line.startswith("DIFFERENT")], expected)

    def test_a_missing_file_and_a_crash_are_differences(self):
        old = self.plays("a")
        status, said = self.compare(old, self.build("b", 'echo "thread main panicked" >&2; exit 101'))
        self.assertEqual(status, 1, said)
        self.assertIn("exit 101 'thread main panicked'", said)
        silent = PLAYS.format(commit="c0", secs=1, lost=0, card="bastions") + "rm $journal"
        status, said = self.compare(old, self.build("silent", silent))
        self.assertEqual(status, 1, said)
        self.assertIn(f"in {self.journal}", said)

    def test_a_long_failure_keeps_the_last_300_characters(self):
        explanation = "x" * 300
        failed = self.build("bad", f'echo "prefix {explanation}" >&2; exit 1')
        result = compare_games.play(Path(failed), compare_games.drawn_games(1, 1)[0])
        self.assertEqual(result.complaint, explanation)

    def test_what_proves_nothing_is_not_a_pass(self):
        old = self.plays("a")
        refuses = 'echo "unknown flag --rivals" >&2; exit 2'
        for (first, second), options, reason in (
            ((old, old), (), "the same file, byte for byte"),
            ((self.build("c", refuses), self.build("d", refuses + " # built again")), (), "not played: unknown flag --rivals"),
            ((old, self.plays("b")), ("--reach", "Slotted limes"), "Slotted limes: in 0 games, so its code is not proved"),
        ):
            status, said = self.compare(first, second, *options)
            self.assertEqual(status, 2, said)
            self.assertIn(reason, said)

    def test_both_builds_skipping_the_same_game_is_incomplete(self):
        game = compare_games.drawn_games(4, 1)[0]
        seed = game[game.index("--start-seed") + 1]
        skip = f'case " $* " in *" --start-seed {seed} "*) exit 3;; esac\n'
        script = skip + PLAYS.format(commit="c0", secs=1, lost=0, card="bastions")
        status, said = self.compare(self.build("a", script), self.build("b", script + "# b"))
        self.assertEqual(status, 2, said)
        self.assertIn("3 of 4 games played", said)
        self.assertIn("not played: exit 3", said)

    def test_a_single_game_suffices_but_zero_does_not(self):
        old, new = self.plays("a"), self.plays("b")
        # These builds differ in content even at the same size and timestamp.
        for path in (old, new):
            os.utime(path, (1234567890, 1234567890))
        for games, expected in (("0", 2), ("1", 0)):
            status, said = self.compare(old, new, "--games", games)
            self.assertEqual(status, expected, said)

    def test_matching_successful_exits_need_a_game_row_and_a_journal(self):
        script = PLAYS.format(commit="c0", secs=1, lost=0, card="bastions")
        for drop in ("rm rows.jsonl", "echo header > rows.jsonl", "rm $journal",
                     "echo ' ' > $journal", "mv $journal rows.jsonl.journal.3.txt",
                     "cp rows.jsonl extra.jsonl", "echo bad-json >> rows.jsonl"):
            with self.subTest(drop=drop):
                old = self.build("a", script + drop)
                new = self.build("b", script + drop + " # b")
                status, said = self.compare(old, new)
                self.assertEqual(status, 2, said)
                self.assertIn("0 of 4 games played, 0 lines", said)

    def test_only_complete_rows_for_the_requested_game_count(self):
        header = dict(kind="header", start_seed=17, players=2, note="a\u2028b")
        game = dict(kind="game", game=0, seed=17, seat=0)
        rival = dict(kind="rival", game=0, seed=17, seat=1)

        def complaint(*rows):
            written = {"rows.jsonl": "\n".join(json.dumps(row, ensure_ascii=False) for row in rows),
                       "rows.jsonl.journal.17.txt": "a decision"}
            return compare_games.missing_evidence(written, ["--start-seed", "17", "--players", "2"])

        self.assertEqual(complaint(header, rival, game), "")
        for bad_header in (None, {}, header | dict(kind="game"), header | dict(start_seed=18),
                           header | dict(players=3), header | dict(players=2.0)):
            with self.subTest(header=bad_header):
                self.assertTrue(complaint(bad_header, game, rival))
        for bad_game in (None, {}, game | dict(game=1), game | dict(seed=18), game | dict(seed=17.0),
                         game | dict(seat=False), game | dict(seat=2), game | dict(seat=1),
                         game | dict(kind="rival"), game | dict(kind="other")):
            with self.subTest(game=bad_game):
                self.assertTrue(complaint(header, bad_game, rival))
        self.assertTrue(complaint(header, game))
        self.assertTrue(complaint(header, game, rival, rival))

    def test_an_invalid_clock_is_not_a_match_after_scrubbing(self):
        script = PLAYS.format(commit="c0", secs=1, lost=0, card="bastions")
        broken = script.replace('"secs":1.5', '"secs":1.5e')
        status, said = self.compare(self.build("a", script), self.build("b", broken))
        self.assertEqual(status, 2, said)
        self.assertIn("0 of 4 games played", said)
        self.assertIn("invalid game file", said)

    def test_report_metadata_is_not_ignored_inside_the_journal(self):
        for text in ("binary sha {}", "in {}s (2.0 games/s)"):
            with self.subTest(text=text):
                a = self.plays("a", card=text.format(1))
                b = self.plays("b", card=text.format(2))
                status, said = self.compare(a, b)
                self.assertEqual(status, 1, said)
                self.assertIn(f"in {self.journal}", said)
                self.assertIn(text.format(1), said)

    def test_metadata_filters_are_limited_to_their_own_output(self):
        script = PLAYS.format(commit="c0", secs=1, lost=0, card="bastions")
        for where, template in (
            ("rows.jsonl", script.replace('"won":true', '"reason":"binary sha WORD"')),
            ("the report", script + """echo '"secs":WORD'"""),
            ("the report", script + 'echo "screen complete · 2 of 2 seats"\necho "binary sha WORD"'),
        ):
            with self.subTest(where=where):
                old = self.build("a", template.replace("WORD", "1"))
                new = self.build("b", template.replace("WORD", "2"))
                status, said = self.compare(old, new)
                self.assertEqual(status, 1, said)
                self.assertIn(f"in {where}\n", said)

    def test_a_seed_names_the_same_games_and_they_are_not_all_alike(self):
        games = compare_games.drawn_games(60, 1)
        self.assertEqual(games, compare_games.drawn_games(60, 1))
        self.assertNotEqual(games, compare_games.drawn_games(60, 2))
        for options in games:
            seed = options[options.index("--start-seed") + 1]
            self.assertEqual(options[options.index("--journal") + 1], seed)
        for flag in ("--map", "--p-on", "--live-genome", "--rivals", "--victory-mask", "--rival-mod"):
            holding = sum(flag in options for options in games)
            self.assertTrue(0 < holding < len(games), f"{flag} in {holding} games")

    def test_some_games_are_against_the_field_the_deity_screens_play(self):
        from deity_gene_screen import PROFILES

        profile = list(PROFILES["rhai-5-live-whole"].gene_screen_args)
        # The profile seats rivals that carry a mod's rules: that is what no
        # other game here does, and what this test would miss if it changed.
        self.assertEqual(profile[profile.index("--rival-mod") + 1], "rhai-5-live")
        self.assertEqual(profile[profile.index("--rival-chairs") + 1], "5")
        at = profile.index("--turns")
        del profile[at:at + 2]
        for fixed_rules in (False, True):
            games = [options for options in compare_games.drawn_games(60, 1, fixed_rules=fixed_rules)
                     if "--rival-mod" in options]
            self.assertTrue(3 <= len(games) <= 12, len(games))
            lengths = set()
            for options in games:
                # Every word of the profile, in the profile's order.
                rest = iter(options)
                self.assertTrue(all(word in rest for word in profile), options)
                self.assertEqual(options[options.index("--players") + 1], "6")
                for once in ("--turns", "--players", "--rivals", "--difficulty"):
                    self.assertEqual(options.count(once), 1, f"{once} in {options}")
                self.assertEqual(options.count("--deployment-genome"), int(fixed_rules))
                lengths.add(options[options.index("--turns") + 1])
            self.assertTrue(len(lengths) > 1, "the field's games are of more than one length")

    def test_a_build_with_one_more_rule_is_compared_on_a_fixed_list(self):
        old = self.carries("a", {"walls-first": "1", "scout-early": "0"})
        more = {"walls-first": "1", "guard-steps-ahead": "0", "scout-early": "0"}
        status, said = self.compare(old, self.carries("b", more), "--reach", "Slotted bastions")
        self.assertEqual(status, 0, said)
        self.assertIn("only NEW carries: guard-steps-ahead", said)
        self.assertIn(f"4 of 4 games played, {self.lines} lines: 0 differ", said)
        # The other way round: a rule taken out.
        status, said = self.compare(self.carries("c", more), old)
        self.assertEqual(status, 0, said)
        self.assertIn("only OLD carries: guard-steps-ahead", said)

    def test_a_changed_game_still_shows_when_the_rules_differ(self):
        old = self.carries("a", {"walls-first": "1", "scout-early": "0"})
        more = {"walls-first": "1", "guard-steps-ahead": "0", "scout-early": "0"}
        status, said = self.compare(old, self.carries("b", more, card="limes"))
        self.assertEqual(status, 1, said)
        self.assertIn(f"in {self.journal}\n", said)
        # Another rule switched in a seat's row is a difference; the new rule's own place is not.
        status, said = self.compare(old, self.carries("c", more | {"scout-early": "1"}))
        self.assertEqual(status, 1, said)
        self.assertIn("in rows.jsonl\n", said)
        self.assertIn('"genome":"11"', said)

    def test_builds_of_one_list_still_draw_their_rules_at_random(self):
        rules = {"walls-first": "1", "scout-early": "0"}
        status, said = self.compare(self.carries("a", rules), self.carries("b", rules))
        self.assertEqual(status, 2, said)
        self.assertIn("not played: this game drew its rules", said)
        self.assertNotIn("carries", said)

    def test_games_on_a_fixed_list_are_the_same_games_without_the_draw(self):
        drawn = compare_games.drawn_games(60, 1)
        fixed = compare_games.drawn_games(60, 1, fixed_rules=True)
        for options, kept in zip(drawn, fixed):
            self.assertEqual(kept[-1], "--deployment-genome")
            self.assertNotIn("--p-on", kept)
            if "--p-on" in options:
                at = options.index("--p-on")
                options = options[:at] + options[at + 2:]
            self.assertEqual(kept[:-1], options)

    def test_rows_lose_only_what_belongs_to_the_other_builds_rules(self):
        rows = ('{"kind":"header","genes":["a","new","b"],"prior":[0.25,0.5,0.75],"families":[["new","b"]],"turns":3}\n'
                '{"kind":"game","genome":"101","label":"new","units":[1,2,3]}\n')
        self.assertEqual(
            compare_games.without_the_rules(rows, frozenset({"new"})),
            '{"kind":"header","genes":["a","b"],"prior":[0.25,0.75],"families":[["b"]],"turns":3}\n'
            '{"kind":"game","genome":"11","label":"new","units":[1,2,3]}\n')
        for text in ("t9 p0 Policies Slotted new\n", "", rows.replace("new", "old")):
            self.assertEqual(compare_games.without_the_rules(text, frozenset({"new"})), text)


if __name__ == "__main__":
    unittest.main()
