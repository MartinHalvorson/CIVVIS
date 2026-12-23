#!/usr/bin/env python3
"""The live screen's deal and its reader (docs/LIVE_SCREEN.md)."""

from __future__ import annotations

import contextlib
import io
import json
import random
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))

import lane_force  # noqa: E402
import live_screen as screen  # noqa: E402

REPO = TOOLS.parent
RULES = {"walls-first": ("city production",), "walls-last": ("city production", "army orders"),
         "ask-friends": ("diplomacy",), "sell-iron": ("trade deals",), "gifts": ("gold purchases",),
         "march": ("army orders",)}


def seatable(tag):
    if tag == "gone":
        return {"arm_flag": None, "reason": "unknown tag"}
    return {"arm_flag": "--civvis-with", "reason": "an opt-in"}


def deal(tags, **words):
    return screen.deal(tags, rules=RULES, live_arm=seatable, **words)


class TheDeal(unittest.TestCase):
    def test_rules_about_different_decisions_share_a_game(self):
        self.assertEqual(deal(["walls-first", "ask-friends", "sell-iron"]),
                         (["walls-first", "ask-friends", "sell-iron"], {}))

    def test_a_pair_on_the_same_decision_keeps_the_first_and_names_the_second(self):
        kept, idle = deal(["walls-first", "ask-friends", "walls-last"])
        self.assertEqual(kept, ["walls-first", "ask-friends"])
        self.assertEqual(list(idle), ["walls-last"])
        self.assertIn("same decision as walls-first: city production", idle["walls-last"])

    def test_two_versions_of_a_rule_and_a_rule_off_the_menu_do_not_share_a_game(self):
        self.assertIn("another version of march", deal(["march", "march-2"])[1]["march-2"])
        kept, idle = deal(["march", "stranger"])
        self.assertEqual(kept, ["march"])
        self.assertIn("stranger not in deploy/live-screen-rules.txt", idle["stranger"])

    def test_one_rule_alone_needs_no_menu(self):
        """The slot dealt one unlisted rule before there was a menu, and still may."""
        self.assertEqual(deal(["stranger"]), (["stranger"], {}))

    def test_a_forced_or_withheld_rule_is_idle_and_the_others_are_still_dealt(self):
        """2026-12-22: the slot's rule was on the force list and nobody knew."""
        kept, idle = deal(["walls-first", "ask-friends", "sell-iron"], with_=["walls-first"], without=["sell-iron"])
        self.assertEqual(kept, ["ask-friends"])
        self.assertIn("force list", idle["walls-first"])
        self.assertIn("withholds it", idle["sell-iron"])

    def test_a_game_carries_four_rules_and_no_unseatable_one(self):
        kept, idle = deal(["gone", "walls-first", "ask-friends", "sell-iron", "gifts", "march"])
        self.assertEqual(kept, ["walls-first", "ask-friends", "sell-iron", "gifts"])
        self.assertEqual(set(idle), {"gone", "march"})
        self.assertIn("at most 4", idle["march"])

    def test_the_words_of_a_run_pair_up_or_are_refused(self):
        self.assertEqual(screen.arms_of("a,b", "on,off"), {"a": "on", "b": "off"})
        self.assertEqual(screen.arms_of(None, None), {})
        for words in (("a,b", "on"), ("a", "maybe"), (None, "on"), ("a", None)):
            with self.subTest(words=words), self.assertRaises(ValueError):
                screen.arms_of(*words)


class TheMenu(unittest.TestCase):
    def test_no_rule_on_the_menu_is_played_one_way_by_a_list(self):
        """The slot's rule was armed in deploy/live-force-on.txt by a pull
        request (#8377), and every game of the next day compared nothing. A
        request that does it again fails here."""
        base = set(lane_force.parse((REPO / "deploy" / "live-force-on.txt").read_text(encoding="utf-8")))
        listed = {"deploy/live-force-on.txt": base,
                  **{f"the {lane} lane list": set(lane_force.read(lane)) for lane in lane_force.lane_files()}}
        for rule in screen.menu():
            for name, tags in listed.items():
                self.assertNotIn(rule, tags, f"{rule} is on {name}: take it off there, or off {screen.MENU.name}")

    def test_every_rule_on_the_menu_can_be_dealt_live(self):
        for rule in screen.menu():
            self.assertEqual(screen.deal([rule]), ([rule], {}))

    def test_the_first_four_rules_share_a_game(self):
        first = list(screen.menu())[:screen.MAX_RULES]
        self.assertEqual(screen.deal(first), (first, {}))

    def test_a_line_the_reader_cannot_place_is_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "menu.txt"
            for text in ("a", "a =", "a = tea", "a = diplomacy\na = research"):
                path.write_text(text)
                with self.subTest(text=text), self.assertRaises(ValueError):
                    screen.menu(path)
            path.write_text("# note\n\na = diplomacy, research  # why\n")
            self.assertEqual(screen.menu(path), {"a": ("diplomacy", "research")})


class TheHostCheck(unittest.TestCase):
    def check(self, slot, forced="", environ=None):
        with tempfile.TemporaryDirectory() as directory:
            paths = {name: Path(directory) / name for name in ("SLOT", "LOCAL_FORCE", "REPO_FORCE")}
            if slot is not None:
                paths["SLOT"].write_text(slot)
            paths["REPO_FORCE"].write_text(forced + "\n")
            out = io.StringIO()
            with mock.patch.multiple(screen, **paths), mock.patch.dict("os.environ", environ or {}, clear=True), \
                    contextlib.redirect_stdout(out):
                code = screen.main(["check"])
            return code, out.getvalue()

    def test_the_check_fails_loudly_on_every_way_a_slot_goes_idle(self):
        first, second = list(screen.menu())[:2]
        self.assertEqual(self.check(f"{first},{second}\n"), (0, f"dealt: {first}\ndealt: {second}\n"))
        for slot, forced, environ, said in (
                (f"{first},{second}", f"x,{second}", {}, f"{second} is dealt to no game: it is on this host's force"),
                (None, "", {}, "names no rule"), ("", "", {}, "names no rule"),
                (f"{first}, {second}", "", {}, "holds a space"),
                (first, "", {"CIVVIS_SCREEN_GENE": second}, "different rules")):
            with self.subTest(slot=slot, forced=forced):
                code, out = self.check(slot, forced, environ)
                self.assertEqual(code, 1)
                self.assertIn("LIVE SCREEN SLOT IDLE", out)
                self.assertIn(said, out)


def game(tag, won, arms, level="deity", **marks):
    return {"tag": tag, "level": level, "map": "m", "rival": "r", "lane": "science", "off": "",
            "arms": arms, "won": float(won), "grade": marks.get("grade", float(won))}


class TheReader(unittest.TestCase):
    @staticmethod
    def games(count, effects, seed=1, lean=0.0):
        """Games at two levels, one far easier, each rule dealt by a coin that
        leans to `on` at the easier level by `lean`."""
        rng = random.Random(seed)
        out = []
        for n in range(count):
            easy = rng.random() < 0.5
            arms = {rule: "on" if rng.random() < 0.5 + (lean if easy else -lean) else "off" for rule in effects}
            chance = (0.7 if easy else 0.2) + sum(size * (0.5 if arms[rule] == "on" else -0.5)
                                                 for rule, size in effects.items())
            out.append(game(f"t{n}", rng.random() < chance, arms, "prince" if easy else "deity"))
        return out

    def test_each_rule_gets_its_own_effect_back_from_shared_games(self):
        found = screen.effects(self.games(4000, {"a": 0.15, "b": 0.0, "c": -0.1}), ["a", "b", "c"], "won")["rules"]
        for rule, planted in (("a", 0.15), ("b", 0.0), ("c", -0.1)):
            self.assertAlmostEqual(found[rule]["effect"], planted, delta=3 * found[rule]["error"], msg=rule)
            self.assertLess(found[rule]["error"], 0.02)

    def test_an_uneven_deal_across_levels_is_not_read_as_an_effect(self):
        read = screen.effects(self.games(3000, {"a": 0.0}, lean=0.2), ["a"], "won")["rules"]["a"]
        self.assertGreater(read["mean_on"] - read["mean_off"], 0.12, "the raw rates are misled")
        self.assertLess(abs(read["z"]), 3, "the balanced one is not")

    def test_too_few_games_read_as_no_answer(self):
        read = screen.effects([game("t", 1, {"a": "on"})], ["a"], "won")
        self.assertEqual((read["games"], read["rules"]), (1, {}))

    def test_the_grade_puts_every_win_above_the_same_game_lost(self):
        even = {"150": {"science": 50, "rival_science": 50, "production": 50, "rival_production": 50,
                "population": 30, "rival_population": 30, "cities": 6, "rival_cities": 6}}
        behind = {"150": {**even["150"], "science": 10, "production": 12, "cities": 2}}
        self.assertAlmostEqual(screen.grade(True, 190, even) - screen.grade(False, 190, even), screen.RESULT_SHARE)
        self.assertGreater(screen.grade(False, 190, even), screen.grade(False, 190, behind))
        self.assertEqual((screen.grade(True, 120, {}), screen.grade(False, 120, {})), (1.0, 0.0),
                         "a game over before the mark is graded on its result")


class TheLedger(unittest.TestCase):
    """The reader over a pulled cache."""

    @staticmethod
    def cache(directory, runs):
        for tag, summary in runs.items():
            path = Path(directory) / "runs" / tag / "summary.json"
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps({"tag": tag, **summary}))
        return Path(directory)

    def test_a_game_won_after_a_reload_is_a_win_of_its_first_segments_arm(self):
        """39% v 41% was read from first segments alone: 28 games won after a
        reload had counted as losses."""
        arms = {"screen_gene": "a", "screen_arm": "on", "screen_arms": {"a": "on", "b": "off"}}
        with tempfile.TemporaryDirectory() as directory:
            cache = self.cache(directory, {
                "civvis-20261220T000000Z": {**arms, "outcome": {"kind": "stalled"}, "last_turn": 90},
                "civvis-20261220T000000Z-cont1": {**arms, "outcome": {"kind": "victory", "won": True}, "last_turn": 140},
            })
            read = screen.read_games(cache, "2026-12-01")
        self.assertEqual([(one["won"], one["arms"]) for one in read], [(1.0, {"a": "on", "b": "off"})])


if __name__ == "__main__":
    unittest.main()
