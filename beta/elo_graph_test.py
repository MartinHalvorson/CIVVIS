#!/usr/bin/env python3
"""Elo over time, on ELO Rankings, drawn in a browser from ratings made for it.

The graph sets the agents' self-play ratings beside the Firaxis AI's, which
are measured in Civilization VI. Until 2026-12-22 nothing said so, nor that
the best agent's lead over Lv 8 Deity by self-play (456 points with the
Diplomatic victory on) is 82 ±228 where the two have met; and on a phone 630
px of the table under the graph stood off the edge. Until the 23rd it led with
the gap by self-play, "at least 45 above", which is 23 below when the same
games are read at that day's ratings.

    python3 beta/elo_graph_test.py
"""

from __future__ import annotations

import json
import pathlib
import shutil
import tempfile
import unittest

import elo_page
from pages_draw_test import browser, opened

PAGE = (pathlib.Path(__file__).resolve().parent / "elo.html").read_text(encoding="utf-8")
DAYS = [f"2026-12-{day:02d}T00:00:00Z" for day in range(10, 17)]


def reading(agents: dict, levels: dict, met: dict) -> dict:
    """One side of the graph: each agent's and level's newest rating and its
    margin, an agent's holding from its one fit, a level's a point a day; and
    the table's figures in Civilization VI, each agent's with how well its
    distance to Deity is known, and Deity's (`met`). `met` may also name the
    agent rated `first` there: its id, name, rating, games, and the gap it has
    to have over each of the others to lead them."""
    return {
        "agents": [{"id": key, "name": name, "tilt": "", "player": f"Lv 4 (Prince) CIVVIS {name}", "version": "20261209", "series": [[DAYS[0], elo - 50, 90, ""], [DAYS[3], elo, margin, ""]]}
                   for key, (name, elo, margin) in agents.items()],
        "fits": 2,
        "firaxis": {
            "to": "2026-12-16T12:00:00Z", "days": 30, "games": 90, "all_games": 90, "rivals": 5,
            "levels": [{"level": level, "name": name, "now": {"elo": elo, "margin": margin, "bound": bound, "games": 30, "wins": 5},
                        "series": [[day, elo, margin, bound, 9] for day in DAYS]} for level, (name, elo, margin, bound) in levels.items()],
        },
        "met": met,
    }


OURS = {"moonshot": ("MoonshotFactory", 1500.0, 80), "holy": ("LeapOfFaith", 1900.4, 110)}
THEIRS = {8: ("Deity", 1799.6, 170, ""), 4: ("Prince", 500.0, 380, "upper")}
SIDES = {
    # A gap inside its margin and one outside it. The table is the one place
    # they are read from, whichever board's self-play is drawn: on the
    # four-player board a hardest level that is only a bound has nothing said.
    ("6p", "off"): (reading(OURS, THEIRS, {"holy": (1970.2, 61, ""), "deity": (1983.4, "")}),
                    "On the leaderboard above, LeapOfFaith (CIVVIS’s best by self-play) is 13 below Lv 8 (Deity) in Civilization VI itself, 1,970 to 1,983. The gap is known to ±61, so either could be the stronger."),
    ("6p", "on"): (reading(OURS, THEIRS, {"holy": (1822.0, 70, ""), "deity": (1674.0, "")}),
                   "On the leaderboard above, LeapOfFaith (CIVVIS’s best by self-play) is 148 above Lv 8 (Deity) in Civilization VI itself, 1,822 to 1,674. That is clear of its ±70 margin."),
    ("4p", "off"): (reading(OURS, THEIRS, {}),
                    "On the leaderboard above, LeapOfFaith (CIVVIS’s best by self-play) is 13 below Lv 8 (Deity) in Civilization VI itself, 1,970 to 1,983. The gap is known to ±61, so either could be the stronger."),
    ("4p", "on"): (reading(OURS, {8: ("Deity", 2400.0, 400, "lower"), 4: THEIRS[4]}, {}), None),
}


def table(sides: dict) -> dict:
    """The one Elo table's record, as far as the graph reads it."""
    met = {"continents6": sides["6p", "on"]["met"], "continents6_no_diplo": sides["6p", "off"]["met"]}
    figure = lambda elo, bound: {"elo": elo, "margin": 220, "bound": bound, "games": 90, "wins": 30}  # noqa: E731
    return {
        "days": 30,
        "columns": [{"key": key, "hardest": {"level": 8, "margins": {"holy": m["holy"][1]}} if "holy" in m else None,
                     "lead": {"id": m["first"][0], "gaps": m["first"][4]} if "first" in m else None} for key, m in met.items()],
        "rows": [{"kind": "agent", "id": "holy", "cheat": 2, "name": "LeapOfFaith", "note": "", "elo": {key: figure(2500.0, "") for key in met}, "self": {}},
                 {"kind": "agent", "id": "holy", "cheat": 0, "name": "LeapOfFaith", "note": "",
                  "elo": {key: figure(m["holy"][0], m["holy"][2]) if "holy" in m else None for key, m in met.items()}, "self": {}},
                 *({"kind": "agent", "id": m["first"][0], "cheat": 0, "name": m["first"][1], "note": "",
                    "elo": {key: {**figure(m["first"][2], ""), "games": m["first"][3]}}, "self": {}} for key, m in met.items() if "first" in m),
                 {"kind": "level", "level": 8, "cheat": 4, "name": "Firaxis", "note": "",
                  "elo": {key: figure(*m["deity"]) if "deity" in m else None for key, m in met.items()}, "self": {}}],
    }


class Graph(unittest.TestCase):
    def setUp(self):
        self.address = self.written({side: data for side, (data, _) in SIDES.items()})
        self.dev = browser(self)

    def written(self, view: dict) -> str:
        """The page with these four sides on its graph: its address."""
        stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-elo-graph-"))
        self.addCleanup(shutil.rmtree, stage, ignore_errors=True)
        record = {**view["4p", "on"], "scoreboard": table(view), "people": [], "simulator": [], "strategies": None, "control": {}, "unlisted": [],
                  "off": {**view["4p", "off"], "people": [], "simulator": [], "strategies": None},
                  "setups": {"continents6": {**view["6p", "on"], "strategies": None}, "continents6_no_diplo": {**view["6p", "off"], "strategies": None}}}
        page = stage / "index.html"
        page.write_text(elo_page.fill(PAGE, record), encoding="utf-8")
        return page.as_uri()

    def picked(self, board: str, side: str, read: str):
        return json.loads(self.dev.evaluate(f"""(() => {{
            document.querySelector('#elo-board [data-board="{board}"]').click();
            document.querySelector('#elo-diplo [data-diplo="{side}"]').click();
            return JSON.stringify({read});
        }})()"""))

    def test_it_says_how_each_is_rated_and_whether_the_best_agent_has_passed_the_hardest_level(self):
        opened(self.dev, self.address, 1280)
        for (board, side), (_, said) in SIDES.items():
            sub, shown, line = self.picked(board, side, """[document.getElementById("elo-over-time-sub").textContent,
                !document.getElementById("elo-over-time-say").hidden, document.getElementById("elo-over-time-say").textContent]""")
            self.assertEqual(sub, "Two scales, not to be compared: CIVVIS AI by self-play, and the Firaxis AI by 6P Continents games in Civilization VI, the last on Dec 16. "
                                  "The table above has its own.", (board, side))
            self.assertEqual((shown, line), (said is not None, said or ""), (board, side))

    HALVES = """(() => { const svg = document.querySelector("#elo-plot svg"), box = svg.getBoundingClientRect();
        const at = (n) => { const r = n.getBoundingClientRect(); return [Math.round(r.top - box.top), Math.round(r.bottom - box.top)]; };
        return { names: [...svg.querySelectorAll(".elo-half")].map((n) => [n.textContent, ...at(n)]), ours: [...svg.querySelectorAll(".elo-line:not(.is-level)")].map(at),
            theirs: [...svg.querySelectorAll(".elo-line.is-level")].map(at), labels: [...svg.querySelectorAll(".elo-label")].map((n) => [n.textContent, ...at(n)]),
            ticks: [...svg.querySelectorAll(".elo-tick")].filter((n) => /^\\d+$/.test(n.textContent)).map((n) => [Number(n.textContent), at(n)[0]]), high: Math.round(box.height),
            over: document.documentElement.scrollWidth - document.documentElement.clientWidth }; })()"""

    def test_our_ratings_and_the_levels_are_drawn_on_scales_of_their_own(self):
        """Until 2026-12-24 they shared an axis: LeapOfFaith's line stood 50
        over Lv 8 (Deity)'s, under a sentence that said 14 below."""
        for width in (1280, 320):
            opened(self.dev, self.address, width)
            seen = self.picked("6p", "off", self.HALVES)
            self.assertEqual([name for name, *_ in seen["names"]],
                             ["Lv 4 (Prince) CIVVIS, by self-play", "Firaxis, by its games in Civilization VI" if width == 1280 else "Firaxis, in Civilization VI"])
            (_, _, first), (_, second, under) = seen["names"]
            self.assertEqual((len(seen["ours"]), len(seen["theirs"])), (2, 2))
            for top, end in seen["ours"]:
                self.assertTrue(first < top <= end < second, (width, seen))
            for top, end in seen["theirs"]:
                self.assertTrue(under < top <= end < seen["high"], (width, seen))
            where = {name: top for name, top, _ in seen["labels"]}
            self.assertLess(max(where["LeapOfFaith"], where["MoonshotFactory"]), second)
            self.assertGreater(min(where["Lv 8 (Deity)"], where["Lv 4 (Prince)"]), second)
            # Each half's numbers run down it once, and no line sits outside.
            numbers = [value for value, _ in seen["ticks"]]
            turn = next(i for i in range(1, len(numbers)) if numbers[i] < numbers[i - 1])
            self.assertEqual((numbers[:turn], numbers[turn:]), (sorted(numbers[:turn]), sorted(numbers[turn:])))
            self.assertTrue(numbers[0] <= 1450 and 1900 <= numbers[turn - 1] <= 2000 and numbers[turn] <= 500 and numbers[-1] >= 1800, numbers)
            self.assertLessEqual(seen["over"], 0)
            # Counted in round numbers, with the bands' wider reach as well.
            banded = self.picked("6p", "off", "(document.querySelector('#elo-ci-toggle [data-ci=\"on\"]').click(), " + self.HALVES + ")")
            wide = [value for value, _ in banded["ticks"]]
            for column in (numbers, wide):
                for one, two in zip(column, column[1:]):
                    if two > one:
                        self.assertEqual((one % (two - one), two - one in (100, 200)), (0, True), column)
        # The card of a moment lists them half by half, not in one order.
        read = """(() => { const svg = document.querySelector("#elo-plot svg"); svg.dispatchEvent(new KeyboardEvent("keydown", { key: "End" }));
            return [...document.getElementById("elo-tip").children].slice(1).map((n) => n.textContent); })()"""
        opened(self.dev, self.address, 1280)
        self.assertEqual(self.picked("6p", "off", read), ["Lv 4 (Prince) CIVVIS, by self-play", "1900Lv 4 (Prince) CIVVIS LeapOfFaith±110", "1500Lv 4 (Prince) CIVVIS MoonshotFactory±80",
                                                          "Firaxis, by its games in Civilization VI", "1800Lv 8 (Deity) Firaxis±170 · 9 g", "≤500Lv 4 (Prince) Firaxis±380 · 9 g"])
        # With nothing of one kind there is one half, and no gap for the other.
        view = {side: data for side, (data, _) in SIDES.items()}
        opened(self.dev, self.written({**view, ("6p", "off"): reading(OURS, {}, {})}), 1280)
        seen = self.picked("6p", "off", self.HALVES)
        self.assertEqual(([name for name, *_ in seen["names"]], len(seen["ours"]), len(seen["theirs"])), (["Lv 4 (Prince) CIVVIS, by self-play"], 2, 0))
        self.assertLess(seen["high"], 330)

    def test_a_gap_the_table_cannot_give_is_not_made_up(self):
        # Never met there, or met and always beaten: the table has no figure,
        # or a bound, and a gap from either would be a number about nothing.
        few = "On the leaderboard above, LeapOfFaith (CIVVIS’s best by self-play) has too few games in Civilization VI to be set against Lv 8 (Deity)."
        for met in ({"deity": (1983.4, "")}, {"holy": (1200.0, 300, "upper"), "deity": (1983.4, "")}, {"holy": (1970.2, 61, ""), "deity": (2400.0, "lower")}):
            opened(self.dev, self.written({**{side: data for side, (data, _) in SIDES.items()}, ("6p", "off"): reading(OURS, THEIRS, met)}), 1280)
            self.assertEqual(self.picked("6p", "off", 'document.getElementById("elo-over-time-say").textContent'), few, met)

    def test_an_agent_leads_in_the_game_itself_only_where_the_gap_is_wide_enough(self):
        """On 2026-12-24 the page said "In Civilization VI, SwingVote leads at
        1,893", 71 over LeapOfFaith from 18 games. The scoreboard asks 283."""
        view = {side: data for side, (data, _) in SIDES.items()}
        said = SIDES["6p", "on"][1]
        for first, more in ((("swing", "SwingVote", 1892.5, 18, {"holy": 283}), " CIVVIS’s highest there is SwingVote, 1,893 from 18 games, but it is not clearly ahead."),
                            (("swing", "SwingVote", 2192.5, 1200, {"holy": 283}), " CIVVIS’s highest there is SwingVote, 2,193 from 1,200 games, clear of the rest."),
                            # Ahead of one of them, and the other is not rated there.
                            (("swing", "SwingVote", 2192.5, 1, {"holy": 283, "moonshot": 100}), " CIVVIS’s highest there is SwingVote, 2,193 from 1 game, but it is not clearly ahead."),
                            # Our best by self-play is first there too.
                            (("holy", "LeapOfFaith", 1822.0, 78, {"swing": 283}), "")):
            met = {"holy": (1822.0, 70, ""), "deity": (1674.0, ""), "first": first}
            opened(self.dev, self.written({**view, ("6p", "on"): reading(OURS, THEIRS, met)}), 1280)
            self.assertEqual(self.picked("6p", "on", 'document.getElementById("elo-over-time-say").textContent'), said + more, first)

    def test_a_rating_that_is_a_floor_is_said_and_drawn_as_one(self):
        """On 2026-12-23 Prince won no table of the six-player runs, so every
        agent's rating there became "at least". The graph drew LeapOfFaith's
        1903 falling to 1844, a floor, and said it stood "45 above" Deity."""
        def floored(holy: float) -> dict:
            side = reading({**OURS, "holy": ("LeapOfFaith", holy, 35)}, THEIRS, {"holy": (1970.2, 61, ""), "deity": (1983.4, "")})
            for agent in side["agents"]:
                agent["series"][-1][3] = "lower"
            return side
        view = {side: data for side, (data, _) in SIDES.items()}
        # One agent unbeaten in a fit Prince did win in: its own mark, no more.
        one = reading(OURS, THEIRS, {})
        one["agents"][0]["series"][-1][3] = "lower"
        address = self.written({**view, ("6p", "off"): floored(1844.5), ("4p", "off"): floored(1780.0), ("4p", "on"): one})
        opened(self.dev, address, 1280)
        read = """(() => { const said = document.getElementById("elo-over-time-floor"), svg = document.querySelector("#elo-plot svg");
            return [document.querySelector("#elo-over-time-say b").textContent, said.hidden ? null : said.textContent, svg.querySelectorAll(".elo-floor").length,
                // The newest fit's level has room of its own before the edge.
                [...svg.querySelectorAll(".elo-line:not(.is-level)")].map((line) => { const [, from, to] = line.getAttribute("d").match(/H([\\d.]+)V[\\d.]+H([\\d.]+)$/);
                    return Math.round(to - from); })]; })()"""
        met = "On the leaderboard above, LeapOfFaith (CIVVIS’s best by self-play) is 13 below Lv 8 (Deity) in Civilization VI itself, 1,970 to 1,983."
        most = "↓ Lv 4 (Prince) is a ceiling (“at most”): no win over CIVVIS."
        why = "↑ CIVVIS ratings are floors (“at least”) since Dec 13: the simulator’s Lv 4 (Prince), which sets the scale, won none of its games. " + most
        said, floor, arrows, room = self.picked("6p", "off", read)
        self.assertEqual((said, floor, arrows), (met, why, 2))
        self.assertGreater(min(room), 20)
        self.assertEqual(self.picked("4p", "off", read)[:3], [met, why, 2])
        self.assertEqual(self.picked("4p", "on", read)[1:3], [most, 1])
        self.assertEqual(self.picked("6p", "on", read)[1:3], [most, 0])
        # A level with no win over us is rated "at most": Prince's line fell
        # from 823 to 503 as those games added up, with nothing to say why.
        self.assertEqual(self.picked("6p", "off", "document.querySelectorAll('#elo-plot .elo-ceiling').length"), 1)
        # Every margin inside its bounds: nothing to say, and no line for it.
        level = {side: reading(OURS, {8: THEIRS[8]}, {}) for side in SIDES}
        opened(self.dev, self.written(level), 1280)
        self.assertEqual(self.picked("6p", "off", read)[1:3], [None, 0])

    def test_a_fit_from_new_games_only_is_marked_where_every_line_steps(self):
        """On 2026-12-23 every agent was rated from one new run, after fits
        that pooled up to ten: 209 points at once for LeapOfFaith, unexplained."""
        view = {side: dict(data) for side, (data, _) in SIDES.items()}
        view["6p", "off"]["afresh"] = [[DAYS[3], 10]]
        address = self.written(view)
        said = "The ratings of Dec 13 are from new games only; the ones just before it also counted older games. So the step on that day shows every change made to the agents since those older games."
        for width, words in ((1280, "rated from new games only"), (320, "new games only")):
            opened(self.dev, address, width)
            read = """(() => { const svg = document.querySelector("#elo-plot svg"), line = svg.querySelector(".elo-afresh");
                const mark = [...svg.querySelectorAll("text")].find((text) => text.textContent.endsWith("new games only"));
                const step = svg.querySelector(".elo-line:not(.is-level)").getAttribute("d").match(/H([\\d.]+)V/);
                return [!!line, mark ? mark.textContent : null, line ? Math.round(line.getAttribute("x1") - step[1]) : 0,
                    mark ? mark.getBoundingClientRect().left >= svg.getBoundingClientRect().left : true, document.getElementById("elo-over-time-note").textContent]; })()"""
            *drawn, note = self.picked("6p", "off", read)
            self.assertEqual(drawn, [True, words, 0, True], width)
            self.assertIn(said, note)
            *drawn, note = self.picked("6p", "on", read)
            self.assertEqual(drawn, [False, None, 0, True], width)
            self.assertNotIn("new games only", note)
        # Two such fits close together are two lines and one label: from
        # 2026-12-25 the second was printed over the first.
        view["6p", "off"]["afresh"] = [[DAYS[2], 10], [DAYS[3], 4]]
        address = self.written(view)
        for width in (1280, 320):
            opened(self.dev, address, width)
            lines, boxes, note = self.picked("6p", "off", """(() => { const svg = document.querySelector("#elo-plot svg");
                const marks = [...svg.querySelectorAll("text")].filter((text) => text.textContent.endsWith("new games only"));
                return [svg.querySelectorAll(".elo-afresh").length, marks.map((mark) => { const r = mark.getBoundingClientRect(); return [r.left, r.right]; }),
                    document.getElementById("elo-over-time-note").textContent]; })()""")
            self.assertEqual(lines, 2, width)
            self.assertTrue(boxes and all(one[1] <= two[0] for one, two in zip(boxes, boxes[1:])), (width, boxes))
            self.assertRegex(note, r"The ratings of \w+ \d+ and \w+ \d+ are from new games only; the ones just before each also counted older games\. So the step on those days")

    def test_every_point_is_in_the_table_and_the_table_in_the_window(self):
        for width in (360, 390, 800, 1159, 1280):
            opened(self.dev, self.address, width)
            hidden, stacked, rows = self.picked("6p", "off", """(() => {
                const table = document.getElementById("elo-points"), box = table.closest(".elo-scroll");
                table.closest("details").open = true;
                return [box.scrollWidth - box.clientWidth, getComputedStyle(table.querySelector("tbody tr")).display === "grid",
                    [...table.querySelectorAll("tbody tr")].map((row) => [...row.cells].filter((cell) => cell.offsetWidth && cell.textContent)
                        .map((cell) => [cell.dataset.label || "", cell.textContent]))];
            })()""")
            self.assertLessEqual(hidden, 0, width)
            self.assertEqual(stacked, width < 1160, width)
            self.assertEqual([row[0][1] for row in rows], [day[:10] + " 00:00" for day in DAYS], width)
            self.assertEqual(rows[1][1:], [["Lv 8 (Deity) Firaxis", "1800±170"], ["Lv 4 (Prince) Firaxis", "≤500±380"]], width)
            self.assertEqual(sorted(rows[3][1:]), [["Lv 4 (Prince) CIVVIS LeapOfFaith 20261209", "1900±110"], ["Lv 4 (Prince) CIVVIS MoonshotFactory 20261209", "1500±80"],
                                                      ["Lv 4 (Prince) Firaxis", "≤500±380"], ["Lv 8 (Deity) Firaxis", "1800±170"]], width)

    def test_ci_bands_respect_one_sided_bounds(self):
        opened(self.dev, self.address, 1280)
        bands = self.picked("6p", "off", """(() => {
            document.querySelector('#elo-ci-toggle [data-ci="on"]').click();
            const svg = document.querySelector("#elo-plot svg");
            const paths = [...svg.querySelectorAll(".elo-band")];
            const princeLine = [...svg.querySelectorAll(".elo-line.is-level")].at(-1);
            const princeY = Number(princeLine.getAttribute("d").match(/M[\\d.]+,([\\d.]+)/)[1]);
            const princeBand = paths.at(-1).getAttribute("d");
            const firstBandTopY = Number(princeBand.match(/M[\\d.]+,([\\d.]+)/)[1]);
            return {count: paths.length, princeY: Math.round(princeY), firstBandTopY: Math.round(firstBandTopY)};
        })()""")
        self.assertEqual(bands["count"], 4)
        # Lv 4 (Prince) is an upper bound ("≤500±380"): its band must sit at/below
        # the ceiling line, never extending above the ceiling (smaller SVG y).
        self.assertEqual(bands["firstBandTopY"], bands["princeY"])

    def test_stale_firaxis_hover_shows_as_of_date(self):
        view = {side: data for side, (data, _) in SIDES.items()}
        stale_side = reading(OURS, THEIRS, {"holy": (1822.0, 70, ""), "deity": (1674.0, "")})
        # Push agents' newest fit 5 days past Firaxis's last benchmark day.
        for agent in stale_side["agents"]:
            agent["series"].append(["2026-12-21T00:00:00Z", agent["series"][-1][1], agent["series"][-1][2], ""])
        opened(self.dev, self.written({**view, ("6p", "on"): stale_side}), 1280)
        read = """(() => { const svg = document.querySelector("#elo-plot svg"); svg.dispatchEvent(new KeyboardEvent("keydown", { key: "End" }));
            return [...document.getElementById("elo-tip").children].map((n) => n.textContent); })()"""
        rows = self.picked("6p", "on", read)
        self.assertTrue(any("as of Dec 16" in r for r in rows), rows)


if __name__ == "__main__":
    unittest.main()
