#!/usr/bin/env python3
"""What Win Analytics says of its own charts, in a browser, on games made for it.

Until 2026-12-22 the page drew how each side wins and when and left it to be
worked out: that Lv 8 Deity wins by Science and CIVVIS by Diplomatic and
Religious victories, thirteen turns sooner; that with both of those off
CIVVIS had won 3 games of 229; and that self-play's tall columns are World
Congress votes. The colours' one legend stood a screen above the charts.

    python3 beta/win_findings_test.py
"""

from __future__ import annotations

import pathlib
import shutil
import tempfile
import unittest

import research_page
from pages_draw_test import browser, opened

PAGE = (pathlib.Path(__file__).resolve().parent / "research.html").read_text(encoding="utf-8")
VICTORIES = ["science", "culture", "diplomatic", "religious", "domination", "score"]


def window(rival: dict, civvis: dict, to: str = "2026-12-16") -> dict:
    """A window of games: for each side, each victory's games by their turn."""
    victories = {}
    for name in VICTORIES:
        turns, won = [0] * 250, [0] * 250
        for turn, games in civvis.get(name, {}).items():
            won[turn - 1] += games
            turns[turn - 1] += games
        for turn, games in rival.get(name, {}).items():
            turns[turn - 1] += games
        victories[name] = {"games": sum(turns), "won": sum(won), "median": None, "turns": turns}
        if any(won):
            victories[name]["won_turns"] = won
    return {"from": "2026-12-01", "to": to, "games": sum(v["games"] for v in victories.values()), "victories": victories}


def votes(on: int, between: int) -> dict:
    """Self-play whose Diplomatic victories land on three votes, and between."""
    return window({}, {"science": {210: 500}, "diplomatic": {162: on, 182: on, 202: on, 170: between, 175: between, 191: between}})


AI = {"science": {186: 80}, "culture": {168: 20}}
RECORD = {
    "turns": 250, "victories": VICTORIES, "level": 8, "self_play_taken": "2026-12-22",
    "self_play": {"name": "CIVVIS self-play", "windows": {
        # All five, or the page leaves out the buttons of those it lacks.
        "1": votes(80, 20), "3": votes(80, 20), "7": votes(80, 20), "30": votes(40, 60), "all": votes(80, 20)}},
    "levels": {
        "8": {"name": "CIVVIS vs Lv 8 Deity AI", "windows": {
            "7": window({"science": {190: 30}}, {"religious": {160: 9}}),
            "30": window(AI, {"diplomatic": {172: 12}, "religious": {165: 6}, "science": {190: 2}}),
            # The same turn either way, so there is no sooner to say.
            "all": window(AI, {"science": {186: 12}, "religious": {186: 12}, "diplomatic": {186: 12}})}},
        # Nine turns between the medians, of sixteen games spread over sixty: Lv
        # 5's of December 23, when it had not been played for ten days.
        "5": {"name": "CIVVIS vs Lv 5 King AI", "windows": {
            days: window({"culture": {turn: 2 for turn in (170, 180, 190, 206, 210, 220, 225, 230)}},
                         {"science": {turn: 5 for turn in (167, 177, 187, 197, 207, 217, 227)}}, to="2026-12-13") for days in ("7", "30", "all")}},
        "4": {"name": "CIVVIS vs Lv 4 Prince AI", "windows": {
            "7": window({"culture": {196: 1}}, {"science": {200: 3}}),
            "30": window({"culture": {196: 1}}, {"science": {200: 30}}),
            "all": window({}, {"science": {200: 30}})}},
    },
    "tournament_rates": {"to": "2026-12-16 12:24Z", "days": [2, 7, 30, None], "games": 229, "since": {"games": 0, "mods": 0}, "tables": {
        "religion_off": {"games": 229, "levels": [{"level": 8, "windows": [
            {"days": 2, "games": 8, "wins": 1}, {"days": 7, "games": 29, "wins": 1},
            {"days": 30, "games": 229, "wins": 3}, {"days": None, "games": 229, "wins": 3}]}]}}},
}

#: What the page says for each level and window of the games against the AI.
SAID = {
    (8, "30"): "The Deity AI wins by Science (80%). CIVVIS wins by Diplomatic (60%) and Religious (30%), typically 14 turns sooner. "
               "With both switched off, it won 3 of 229 games.",
    (8, "7"): "The Deity AI wins by Science (100%). CIVVIS won only 9 games: too few to say how.",
    (8, "all"): "The Deity AI wins by Science (80%). CIVVIS wins by Science (33%), Diplomatic (33%) and Religious (33%).",
    (4, "30"): "CIVVIS wins by Science (100%). The Prince AI won only 1 game: too few to say how.",
    (4, "all"): "CIVVIS wins by Science (100%). The Prince AI won none.",
    (4, "7"): None,
    # A difference that could be luck is not said.
    (5, "30"): "The King AI wins by Culture (100%). CIVVIS wins by Science (100%).",
}


class Findings(unittest.TestCase):
    def setUp(self):
        stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-win-findings-"))
        self.addCleanup(shutil.rmtree, stage, ignore_errors=True)
        page = stage / "index.html"
        page.write_text(research_page.fill(PAGE, RECORD), encoding="utf-8")
        self.dev = browser(self)
        self.address = page.as_uri()
        opened(self.dev, self.address, 1280)

    def said(self, chart: str) -> str | None:
        return self.dev.evaluate(f'(() => {{ const say = document.getElementById("res-say-{chart}"); return say.offsetHeight ? say.textContent.trim() : null; }})()')

    def press(self, group: str, window_: str) -> None:
        self.dev.evaluate(f"document.querySelector('#res-window-{group} [data-window=\"{window_}\"]').click()")

    def test_each_side_s_ways_to_win_are_said_for_the_level_and_window_chosen(self):
        for (level, window_), wanted in SAID.items():
            with self.subTest(level=level, window=window_):
                self.dev.evaluate(f"(() => {{ const at = document.getElementById('res-level'); at.value = {level}; at.dispatchEvent(new Event('input')); }})()")
                self.press("ai", window_)
                self.assertEqual(self.said("ai"), wanted)
        self.assertEqual(self.dev.console, [])

    def test_a_level_not_played_of_late_says_so(self):
        # A window counts back from the level's own newest game, so "Last 7
        # days" of a level last played on the 13th is no week of this one.
        for level, dates in ((8, "Dec 1\u201316"), (5, "Dec 1\u201313, none since")):
            self.dev.evaluate(f"(() => {{ const at = document.getElementById('res-level'); at.value = {level}; at.dispatchEvent(new Event('input')); }})()")
            for window_ in ("7", "30", "all"):
                self.press("ai", window_)
                self.assertEqual(self.dev.evaluate("document.querySelector('#res-side-ai [data-count]').textContent.split(' \u00b7 ')[1]"), dates, (level, window_))

    def rated(self, on: dict, off: dict | None) -> str | None:
        """What is said over the tables of two kinds of game: each level's
        `(wins, games)` in the last 30 days, and in all where they differ."""
        def table(levels: dict) -> dict:
            rows = [{"level": n, "windows": [{"days": days, "wins": wins, "games": games} for days, (wins, games) in
                                             ((2, (0, 0)), (7, (0, 0)), (30, held[0]), (None, held[-1]))]} for n, *held in
                    ((n, *(held if isinstance(held, list) else [held])) for n, held in sorted(levels.items(), reverse=True))]
            return {"games": 1, "levels": rows}
        tables = {"on": table(on), **({"off": table(off)} if off else {})}
        page = pathlib.Path(tempfile.mkdtemp(prefix="civvis-win-rates-")) / "index.html"
        self.addCleanup(shutil.rmtree, page.parent, ignore_errors=True)
        page.write_text(research_page.fill(PAGE, {**RECORD, "tournament_rates": {**RECORD["tournament_rates"], "tables": tables}}), encoding="utf-8")
        opened(self.dev, page.as_uri(), 1280)
        return self.said("tourney")

    def test_the_levels_civvis_beats_are_said_over_the_tables(self):
        # As the tables stood on 2026-12-23: twenty cells, and what they come
        # to was the reader's to work out.
        on = {8: [(64, 189), (88, 315)], 7: (10, 31), 6: (25, 32), 5: (24, 29), 4: (35, 35)}
        off = {8: [(35, 270), (35, 316)], 7: (9, 36), 6: (14, 40), 5: (21, 30), 4: (34, 34)}
        self.assertEqual(self.rated(on, off), "In the last 30 days, CIVVIS clearly won most games (95% CI) up to Lv 6 Emperor, and 34% against Lv 8 Deity. "
                                              "With Diplomatic off: up to Lv 5 King, and 13% against Deity.")
        # A level with too few games in the month: every game counts instead,
        # in both halves of the sentence.
        self.assertEqual(self.rated({**on, 5: [(3, 4), (24, 29)]}, off), "In all its games, CIVVIS clearly won most games (95% CI) up to Lv 6 Emperor, and 28% against Lv 8 Deity. "
                                                                        "With Diplomatic off: up to Lv 5 King, and 11% against Deity.")
        # 13 of 20 could be half of them, so it is noted as a small sample
        # rather than clearly beaten, and a level over it is not reached.
        self.assertEqual(self.rated({8: (19, 20), 5: (13, 20), 4: (20, 20)}, {8: (20, 20), 4: (2, 20)}),
                         "In the last 30 days, CIVVIS clearly won most games (95% CI) up to Lv 4 Prince (>50% at Lv 5, small sample), and 95% against Lv 8 Deity. "
                         "With Diplomatic off: at no level, and 100% against Deity.")
        # Multiple contiguous small-sample levels over 50% (as on 2026-12-28).
        dec28_on = {8: (32, 107), 7: (2, 10), 6: (7, 12), 5: (7, 9), 4: (15, 15)}
        dec28_off = {8: (9, 78), 7: (2, 12), 6: (3, 12), 5: (8, 10), 4: (14, 14)}
        self.assertEqual(self.rated(dec28_on, dec28_off),
                         "In the last 30 days, CIVVIS clearly won most games (95% CI) up to Lv 4 Prince (>50% at Lv 5\u20136, small samples), and 30% against Lv 8 Deity. "
                         "With Diplomatic off: up to Lv 4 Prince (>50% at Lv 5, small sample), and 12% against Deity.")
        self.assertIsNone(self.rated({8: (1, 3)}, off))
        self.assertIsNone(self.rated(on, None))
        self.assertEqual(self.dev.console, [])

    def test_the_votes_are_said_only_where_the_columns_are_the_votes(self):
        self.assertEqual(self.said("self_play"), "The green spikes are World Congress votes. 80% of Diplomatic victories land on turns 162, 182 and 202.")
        # Three turns that are no votes apart are the tallest here.
        self.press("self_play", "30")
        self.assertIsNone(self.said("self_play"))
        self.press("self_play", "7")
        press = "document.querySelector('#res-legend [data-victory=\"%s\"]').click()"
        self.dev.evaluate(press % "science")
        self.assertIsNone(self.said("self_play"))
        self.dev.evaluate(press % "diplomatic")
        self.assertIsNotNone(self.said("self_play"))

    def test_nothing_runs_past_the_narrowest_phone(self):
        # At 320 px the five windows' buttons took the page 17 px past it. A
        # phone's scrollbar takes no room, so this is one width on every
        # computer.
        for width in (300, 320, 360):
            self.dev.call("Emulation.setDeviceMetricsOverride", {"width": width, "height": 800, "deviceScaleFactor": 2, "mobile": True})
            seen, past = self.dev.evaluate("""(async () => {
                for (let i = 0; i < 4; i++) await new Promise((done) => requestAnimationFrame(done));
                const edge = document.documentElement.clientWidth;
                return [edge, [...document.querySelectorAll("#res-record *")].filter((one) => one.getBoundingClientRect().right > edge + 1)
                    .map((one) => (one.id || one.getAttribute("class") || one.tagName) + " " + one.textContent.trim().slice(0, 40))];
            })()""")
            self.assertEqual((seen, past), (width, []))
        self.assertEqual(self.dev.evaluate("""[...document.querySelectorAll("#res-window-self_play button")].filter((one) => one.offsetWidth).length"""), 5)

    def test_each_chart_carries_the_key_to_its_own_colours(self):
        keys = """[...document.querySelectorAll("[data-mix]")].map((key) => key.offsetHeight
            ? [...key.children].map((one) => one.textContent + (getComputedStyle(one.firstChild).backgroundColor === "rgba(0, 0, 0, 0)" ? " no colour" : "")) : null)"""
        # Every game, then the AI's wins, then CIVVIS's: shares of their own.
        self.assertEqual(self.dev.evaluate(keys), [
            ["Science68%", "Culture17%", "Diplomatic10%", "Religious5.0%"],
            ["Science80%", "Culture20%"],
            ["Science10%", "Diplomatic60%", "Religious30%"]])
        self.assertEqual(self.dev.evaluate('document.getElementById("res-legend").innerText.split(/\\s+/).join(" ")'),
                         "Science 63% Culture 0% Diplomatic 38% Religious 0% Domination 0% Score 0%")
        # With one victory picked out its share stands by the title instead.
        self.dev.evaluate("document.querySelector('#res-legend [data-victory=\"science\"]').click()")
        self.assertEqual(self.dev.evaluate(keys), [None, None, None])


if __name__ == "__main__":
    unittest.main()
