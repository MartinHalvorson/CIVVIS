#!/usr/bin/env python3
"""Elo over time, on ELO Rankings, drawn in a browser from ratings made for it.

The graph sets the agents' self-play ratings beside the Firaxis AI's, which
are measured in Civilization VI. Until 2026-12-22 nothing said so, nor that
the best agent's lead over Lv 8 Deity by self-play (456 points with the
Diplomatic victory on) is 82 ±228 where the two have met; and on a phone 630
px of the table under the graph stood off the edge.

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
    the agents' ratings in Civilization VI."""
    return {
        "agents": [{"id": key, "name": name, "tilt": "", "series": [[DAYS[0], elo - 50, 90, ""], [DAYS[3], elo, margin, ""]]}
                   for key, (name, elo, margin) in agents.items()],
        "fits": 2,
        "firaxis": {
            "to": "2026-12-16T12:00:00Z", "days": 30, "games": 90, "all_games": 90, "rivals": 5,
            "levels": [{"level": level, "name": name, "now": {"elo": elo, "margin": margin, "bound": bound, "games": 30, "wins": 5},
                        "series": [[day, elo, margin, bound, 9] for day in DAYS]} for level, (name, elo, margin, bound) in levels.items()],
            "agents": [{"id": key, "name": key, "tilt": "", "now": {"elo": elo, "margin": margin, "bound": bound, "games": 9, "wins": 3}, "levels": []}
                       for key, (elo, margin, bound) in met.items()],
        },
    }


OURS = {"moonshot": ("MoonshotMaven", 1500.0, 80), "holy": ("HolyRoller", 1900.4, 110)}
THEIRS = {8: ("Deity", 1799.6, 170, ""), 4: ("Prince", 500.0, 380, "upper")}
SIDES = {
    # A gap inside the margin, one outside it, an agent never met, and a
    # hardest level that is only a bound: nothing to be above.
    ("6p", "off"): (reading(OURS, THEIRS, {"holy": (1761.7, 196, ""), "moonshot": (1900.0, 90, "")}),
                    "HolyRoller is 100 above Lv 8 Deity by self-play and 38 below it in Civilization VI itself. Its margin there is ±196, so either could be the stronger."),
    ("6p", "on"): (reading(OURS, THEIRS, {"holy": (2150.0, 196, "")}),
                   "HolyRoller is 100 above Lv 8 Deity by self-play and 350 above it in Civilization VI itself. That is clear of its ±196 margin."),
    ("4p", "off"): (reading(OURS, THEIRS, {"holy": (1200.0, 400, "upper")}),
                    "HolyRoller is 100 above Lv 8 Deity by self-play. It has too few games in Civilization VI to be placed there."),
    ("4p", "on"): (reading(OURS, {8: ("Deity", 2400.0, 400, "lower"), 4: THEIRS[4]}, {}), None),
}


class Graph(unittest.TestCase):
    def setUp(self):
        stage = pathlib.Path(tempfile.mkdtemp(prefix="civvis-elo-graph-"))
        self.addCleanup(shutil.rmtree, stage, ignore_errors=True)
        view = {side: data for side, (data, _) in SIDES.items()}
        record = {**view["4p", "on"], "people": [], "simulator": [], "strategies": None, "control": {}, "unlisted": [],
                  "off": {**view["4p", "off"], "people": [], "simulator": [], "strategies": None},
                  "setups": {"continents6": {**view["6p", "on"], "strategies": None}, "continents6_no_diplo": {**view["6p", "off"], "strategies": None}}}
        page = stage / "index.html"
        page.write_text(elo_page.fill(PAGE, record), encoding="utf-8")
        self.address = page.as_uri()
        self.dev = browser(self)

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
            self.assertEqual(sub, "CIVVIS AI (solid) by self-play. The Firaxis AI (dashed) by 6P Continents games in Civilization VI, the last on Dec 16.", (board, side))
            self.assertEqual((shown, line), (said is not None, said or ""), (board, side))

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
            self.assertEqual(rows[1][1:], [["Lv 8 Deity", "1800±170"], ["Lv 4 Prince", "≤500±380"]], width)
            self.assertEqual(sorted(rows[3][1:]), [["HolyRoller", "1900±110"], ["Lv 4 Prince", "≤500±380"], ["Lv 8 Deity", "1800±170"], ["MoonshotMaven", "1500±80"]], width)


if __name__ == "__main__":
    unittest.main()
