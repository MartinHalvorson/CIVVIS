#!/usr/bin/env python3
"""The home page's rankings column is derived from this tree and fits its slot."""

from __future__ import annotations

import contextlib
import io
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import unittest
import unittest.mock

import elo_page
import home_rankings
import performance_page
import research_page

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
# The two rankings stood on Win Analytics, the first page under Charts/, from
# 2026-11-22 (operator: "move 2 charts on home/ to charts/") and moved on
# 2026-11-23: the player strategies to ELO Rankings, the civ records to Civ
# Analytics (operator: "add that to a new page: Charts/ELO Rankings ... at
# the top of this page is the player straetgies, pulled from win analytics,
# add another page: Civ Analytics. First can be the civ records (pulled from
# win analytics), then early build order"). The home page is its videos,
# with the Firaxis Civ 6 AI benchmark copied over them from Win Analytics
# and, over that since 2026-11-27, ELO Rankings (`elo_table_test.py`).
CHARTS = (BETA / "research.html").read_text(encoding="utf-8")
ELO = elo_page.with_scoreboard((BETA / "elo.html").read_text(encoding="utf-8"))
CIVS = (BETA / "civs.html").read_text(encoding="utf-8")
LANDING = (BETA / "landing.html").read_text(encoding="utf-8")
TOURNAMENTS = (BETA / "tournaments.html").read_text(encoding="utf-8")
PAGES = {
    name: (BETA / f"{name}.html").read_text(encoding="utf-8")
    for name in ("landing", "research", "elo", "civs", "performance", "tournaments")
}
#: A page with the rankings' slot, as Win Analytics carried it from
#: 2026-11-22 to 2026-11-23: no page of head's has it any more, and a lane
#: pinned to a revision of those days is still filled by this script.
SLOTTED = (
    '<section class="res-section rank-card" id="rank-strategies" hidden></section>\n'
    '<section class="res-section rank-card" id="rank-civs" hidden></section>\n'
    '<script type="application/json" id="rankings-data">null</script>\n'
    "<script>/* the two lists */</script>\n"
)

sys.path.insert(0, str(ROOT / "tools"))
import civ6_ladder  # noqa: E402

#: A CI runner has no git identity; supplied through the environment so the
#: suite never writes to any repository's config.
PROBE = {
    "GIT_AUTHOR_NAME": "rankings probe",
    "GIT_AUTHOR_EMAIL": "probe@civvis.invalid",
    "GIT_COMMITTER_NAME": "rankings probe",
    "GIT_COMMITTER_EMAIL": "probe@civvis.invalid",
}


def git(repo: pathlib.Path, *args: str, stdin: str | None = None) -> str:
    return subprocess.run(
        ["git", "-C", str(repo), *args], input=stdin, capture_output=True, text=True, check=True,
        env={**os.environ, **PROBE},
    ).stdout.strip()


def run(tag: str, outcome: str, civ: str | None = None, **more) -> dict:
    """One line of the results file, as `civ6_ladder.result_row` writes it:
    a Lv 8 game, on a day the civ table counts unless the line says another."""
    return {
        "tag": tag,
        "game": re.sub(r"-cont\d+$", "", tag),
        "utc": "2026-11-17T00:00:00Z",
        "civ": f"CIVILIZATION_{civ}" if civ else None,
        "difficulty": "DIFFICULTY_DEITY",
        "outcome": outcome,
        "victory": None,
        **more,
    }


def with_ledger(clone: pathlib.Path, rows: list[dict]) -> None:
    """A clone whose fetched `ledger` branch holds these result lines."""
    git(clone, "init", "-q")
    text = "".join(json.dumps(row) + "\n" for row in rows)
    blob = git(clone, "hash-object", "-w", "--stdin", stdin=text)
    tree = git(clone, "mktree", stdin=f"100644 blob {blob}\tresults.jsonl\n")
    git(clone, "update-ref", "refs/remotes/origin/ledger", git(clone, "commit-tree", tree, "-m", "ledger"))


class HomeRankings(unittest.TestCase):
    def test_each_agent_carries_its_95_percent_margin_and_the_window_its_runs(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = pathlib.Path(scratch)
            (root / "data").mkdir()
            (root / "src").mkdir()
            (root / "src" / "strategies.rs").write_text(
                (ROOT / "src" / "strategies.rs").read_text(encoding="utf-8"), encoding="utf-8"
            )
            rating = {"elo": 1200.0, "sd": 40.0, "games": 100, "wins": 30, "bound": ""}
            published = {
                "tables": 2640,
                "players": 4,
                "turns": 250,
                "runs": [{"run": "", "tables": 1320}, {"run": "2026-11-23-15125c4", "tables": 1320}],
                "ratings": {"jack": rating, "holy": dict(rating, margin95=50.0), "stock": dict(rating, elo=1000.0)},
                "ladder": {},
            }
            (root / "data" / "strategy_elo.json").write_text(json.dumps(published), encoding="utf-8")
            ranking = home_rankings.strategies(root)
        margins = {row["id"]: row["margin"] for row in ranking["rows"] if row["kind"] == "agent"}
        # A file without `margin95` (written before it existed) gets 1.96 sd.
        self.assertEqual(margins["jack"], 78)
        self.assertEqual(margins["holy"], 50.0)
        self.assertEqual((ranking["runs"], ranking["latest_run"]), (2, "2026-11-23"))
        self.assertIn('["±", "95% margin of error, white if over " + UNSURE,', ELO)

    def test_the_agents_are_ranked_by_published_elo_under_their_handles(self):
        published = json.loads((ROOT / "data" / "strategy_elo.json").read_text(encoding="utf-8"))
        ranking = home_rankings.strategies(ROOT)
        rows = ranking["rows"]
        self.assertEqual([row["elo"] for row in rows], sorted((row["elo"] for row in rows), reverse=True))
        agents = [row for row in rows if row["kind"] == "agent"]
        rated = {key for key in published["ratings"] if not key.startswith("civ6:")}
        self.assertEqual({row["id"] for row in agents}, rated)
        for row in agents:
            # The roster is read out of Rust source by pattern. If its shape
            # moves, an agent falls back to its bare id: caught here, at head,
            # rather than on the published page.
            self.assertNotEqual(row["name"], row["id"], f"{row['id']} lost its handle")
            self.assertTrue(row["tilt"], f"{row['id']} lost its tilt")
            self.assertEqual(row["elo"], published["ratings"][row["id"]]["elo"])
        rungs = [row for row in rows if row["kind"] == "rung"]
        # Rungs the tables cannot tell apart share a row ("Prince · King").
        self.assertIn("Prince", [name for row in rungs for name in row["name"].split(" · ")])
        # A rung's level number is its place on the engine's own ladder.
        strategies_rs = (ROOT / "src" / "strategies.rs").read_text(encoding="utf-8")
        ladder = re.search(r"CIV6_RUNGS: \[.*?\] = \[(.*?)\];", strategies_rs, re.S)
        self.assertEqual(re.findall(r'\("(\w+)",', ladder[1]), home_rankings.CIV6_RUNGS)
        levels = {name: lv for row in rungs for name, lv in zip(row["name"].split(" · "), row["levels"])}
        self.assertEqual((levels["Settler"], levels["Prince"], levels["King"], levels["Deity"]), (1, 4, 5, 8))
        self.assertEqual(sorted(levels.values()), list(range(1, 9)))
        # Civilization VI's own AI at a level is named here as the viewer
        # names it beside a live game: the level, then whose AI it is ("Lv 8
        # (Deity) Firaxis"). The viewer's half is pinned in
        # `src/strategies.rs`, and the two are held to the same words here.
        self.assertEqual(elo_page.player_name(8, "Firaxis"), "Lv 8 (Deity) Firaxis")
        self.assertIn('json!("Lv 8 (Deity) Firaxis")', strategies_rs)
        # ELO Rankings names each level the same way, among the agents.
        self.assertIn('const levelName = (l) => "Lv " + l.level + " (" + l.name + ")";', ELO)
        self.assertIn('name: levelName(l) + " Firaxis"', ELO)
        self.assertNotIn('"Civ VI "', ELO)
        named = [name for row in rungs for name in row["name"].split(" · ")]
        self.assertEqual(sorted(named), sorted(rung.title() for rung in published["ladder"]))
        # A level carries its 95% margin as an agent does: the widest of the
        # rungs sharing its row, and none on the rung the scale is pinned at
        # unless it shares its row.
        for row in rungs:
            margins = [published["ratings"][f"civ6:{name.lower()}"]["margin95"] for name in row["name"].split(" · ")]
            self.assertEqual(row["margin"], max(margins), row["name"])
        self.assertGreater(max(row["margin"] for row in rungs), 0)

    def test_the_civs_are_ranked_by_win_rate_over_the_recorded_games(self):
        # How a game is counted, over every level and every day; which games
        # the page's table counts is the next test.
        names = ["Greece", "Korea", "Gran Colombia", "Ottomans", "Babylon", "Rome"]
        rows = [
            # Greece: two wins at two levels, and a loss of each kind.
            run("g1", "win", "GREECE", victory="VICTORY_CULTURE", utc="2026-11-18T05:00:00Z"),
            run("g2", "win", "GREECE", victory="VICTORY_DIPLOMATIC", difficulty="DIFFICULTY_KING"),
            run("g3", "rival_victory", "GREECE", victory="VICTORY_TECHNOLOGY"),
            run("g4", "defeat", "GREECE"),
            run("g5", "abandoned", "GREECE"),
            # A game somebody stopped is not a result, however many there are.
            run("g6", "unfinished", "GREECE", utc="2026-12-25T00:00:00Z"),
            run("g7", "unfinished", "GREECE"),
            # Korea: one game in three runs. The first two were parked and
            # reloaded, the first before the run recorded its civ; the game
            # is the win its last run ended on, once.
            run("k1", "unfinished"),
            run("k1-cont1", "unfinished", "KOREA"),
            run("k1-cont2", "win", "KOREA", victory="VICTORY_TECHNOLOGY"),
            run("k2", "win", "KOREA", victory="VICTORY_TECHNOLOGY"),
            # Two wins each: the better win rate stands higher, and Korea's
            # two wins without a loss stand above one win without a loss.
            run("c1", "win", "GRAN_COLOMBIA", victory="VICTORY_CONQUEST", difficulty="DIFFICULTY_EMPEROR"),
            run("c2", "win", "GRAN_COLOMBIA", victory="VICTORY_CONQUEST", difficulty="DIFFICULTY_EMPEROR"),
            run("c3", "abandoned", "GRAN_COLOMBIA"),
            # One win each, no losses: by name. Neither type title-cases
            # into the engine's name for the civ.
            run("o1", "win", "OTTOMAN", victory="VICTORY_DIPLOMATIC", difficulty="DIFFICULTY_IMMORTAL"),
            run("b1", "win", "BABYLON_STK", victory="VICTORY_TECHNOLOGY"),
            # Played and never won: counted as played, not listed.
            run("r1", "rival_victory", "ROME"),
            # A win whose game recorded no civ belongs to no row.
            run("x1", "win", victory="VICTORY_SCORE", difficulty="DIFFICULTY_SETTLER"),
            # A line in words this reader does not know is not a result.
            run("z1", "forfeit", "ROME"),
        ]
        ranking = home_rankings.civ_ranking(rows, names, civ6_level=None, since=None)
        self.assertEqual(
            [(row["name"], row["wins"], row["losses"]) for row in ranking["rows"]],
            [("Korea", 2, 0), ("Babylon", 1, 0), ("Ottomans", 1, 0), ("Gran Colombia", 2, 1), ("Greece", 2, 3)],
        )
        by_name = {row["name"]: row for row in ranking["rows"]}
        self.assertEqual(by_name["Greece"]["won"], ["Lv 8 Culture", "Lv 5 Diplomatic"])
        self.assertEqual(by_name["Gran Colombia"]["won"], ["Lv 6 Domination \u00d72"])
        self.assertEqual(by_name["Korea"]["won"], ["Lv 8 Science \u00d72"])
        self.assertEqual([by_name[name]["best"] for name in ("Greece", "Gran Colombia", "Ottomans")], [8, 6, 7])
        self.assertEqual(by_name["Ottomans"]["civ"], "CIVILIZATION_OTTOMAN")
        self.assertEqual(
            {key: value for key, value in ranking.items() if key != "rows"},
            {
                "level": None, "since": None,
                "games": 14, "wins": 9, "unfinished": 2, "unattributed_wins": 1,
                "played": 6, "winners": 5,
                # The last finished game's day; a stopped game does not move it.
                "through": "2026-11-18",
            },
        )
        # Nothing finished is nothing to show.
        self.assertIsNone(home_rankings.civ_ranking([run("g6", "unfinished", "GREECE")], names))

    def test_the_civ_table_counts_the_lv_8_games_from_2026_11_16(self):
        # Operator 2026-11-19: "our winningest civs ranking should be by win %.
        # and just limited to lv 8 games, starting from 11/16".
        self.assertEqual((home_rankings.CIVS_LEVEL, home_rankings.CIVS_SINCE), (8, "2026-11-16"))
        names = ["Greece", "Korea", "Rome", "Mali"]
        rows = [
            # Greece, 1-1: a game launched in the day's first minutes counts.
            run("civvis-20261116T000500Z", "win", "GREECE", victory="VICTORY_CULTURE", utc="2026-11-16T00:20:00Z"),
            run("civvis-20261117T120000Z", "rival_victory", "GREECE", utc="2026-11-17T12:15:00Z"),
            # One launched the evening before does not, though it ended on the day.
            run("civvis-20261115T235500Z", "win", "GREECE", victory="VICTORY_CULTURE", utc="2026-11-16T00:10:00Z"),
            # Nor does an older game reloaded since: a game begins once.
            run("civvis-20261114T100000Z", "unfinished", "GREECE", utc="2026-11-14T10:30:00Z"),
            run("civvis-20261114T100000Z-cont1", "win", "GREECE", victory="VICTORY_SCORE", utc="2026-11-18T09:00:00Z"),
            # A stopped game counts as stopped only inside the window.
            run("civvis-20261117T140000Z", "unfinished", "GREECE", utc="2026-11-17T14:05:00Z"),
            run("civvis-20261115T140000Z", "unfinished", "GREECE", utc="2026-11-15T14:05:00Z"),
            # Rome, 0-1: a win below Lv 8 is not counted, whenever it was.
            run("civvis-20261118T100000Z", "win", "ROME", victory="VICTORY_SCORE", difficulty="DIFFICULTY_IMMORTAL",
                utc="2026-11-18T10:20:00Z"),
            run("civvis-20261118T110000Z", "defeat", "ROME", utc="2026-11-18T11:20:00Z"),
            # Korea, 1-0: the best rate leads, on one win.
            run("civvis-20261118T120000Z", "win", "KOREA", victory="VICTORY_TECHNOLOGY", utc="2026-11-18T12:20:00Z"),
            # Mali, 2-2: Greece's rate on more wins, so above Greece. A tag
            # with no stamp is placed by the day its first run was recorded.
            run("probe-a", "win", "MALI", victory="VICTORY_SCORE", utc="2026-11-16T08:00:00Z"),
            run("probe-b", "win", "MALI", victory="VICTORY_SCORE", utc="2026-11-15T23:00:00Z"),
            run("civvis-20261119T090000Z", "win", "MALI", victory="VICTORY_TECHNOLOGY", utc="2026-11-19T09:20:00Z"),
            run("civvis-20261119T100000Z", "abandoned", "MALI", utc="2026-11-19T10:05:00Z"),
            run("civvis-20261119T110000Z", "defeat", "MALI", utc="2026-11-19T11:20:00Z"),
        ]
        ranking = home_rankings.civ_ranking(rows, names)
        self.assertEqual(
            [(row["name"], row["wins"], row["losses"]) for row in ranking["rows"]],
            [("Korea", 1, 0), ("Mali", 2, 2), ("Greece", 1, 1)],
        )
        self.assertEqual(
            {key: value for key, value in ranking.items() if key != "rows"},
            {
                "level": 8, "since": "2026-11-16",
                "games": 8, "wins": 4, "unfinished": 1, "unattributed_wins": 0,
                "played": 4, "winners": 3, "through": "2026-11-19",
            },
        )
        # The level and the day are each their own bound.
        immortal = home_rankings.civ_ranking(rows, names, civ6_level=7, since=None)
        self.assertEqual([(row["name"], row["wins"], row["losses"]) for row in immortal["rows"]], [("Rome", 1, 0)])
        every_day = home_rankings.civ_ranking(rows, names, since=None)
        self.assertEqual(
            [(row["name"], row["wins"], row["losses"]) for row in every_day["rows"]],
            [("Korea", 1, 0), ("Greece", 3, 1), ("Mali", 3, 2)],
        )
        # The page leads a row with the rate it is ranked by, the record
        # beside it, and says which games were counted: the level in the
        # card's title ("Against Lv 8 Deity AI"), the day under it. The line
        # under the title said both, at length, until 2026-11-24 (operator:
        # "there is too much text on pages, particualrly home/ and charts/").
        for line in (
            'const figure = el("span", "rank-value", (100 * wins / (wins + losses)).toFixed(1) + "%");',
            'figure.append(el("small", "", fmt(wins) + "\\u2013" + fmt(losses)));',
            'const item = civRow(i, c.name, c.wins, c.losses,',
            'card.querySelector(".rank-title").textContent = civs.level ? "Against " + levelName(civs.level) + " AI" : "Against Civilization VI\\u2019s AI";',
            'sub.textContent = "Win rate as each civ" + (civs.since ? ", since " : "");',
            'if (civs.since) sub.append(el("span", "rank-day", day(civs.since)));',
        ):
            self.assertIn(line, CIVS)

    def test_a_civ_s_par_is_the_games_its_own_were_played_among(self):
        rows, tables = [], {}
        def played(day, table, civ, wins, losses):
            for n in range(wins + losses):
                tag = f"civvis-202611{day}T{len(rows):06}Z"
                rows.append(run(tag, "win" if n < wins else "defeat", civ, victory="VICTORY_SCORE", utc=f"2026-11-{day}T23:00:00Z"))
                tables[tag] = table
        # One week, 1 of 20 won with the Religious victory off and 10 of 20
        # with it on. Rome's games were mostly the first kind and Greece's the
        # second, and each won what its games did.
        played(17, "religion_off", "ROME", 1, 15)
        played(17, "religion_off", "GREECE", 0, 4)
        played(17, "off", "ROME", 2, 2)
        played(17, "off", "GREECE", 8, 8)
        ranking = home_rankings.civ_ranking(rows, ["Rome", "Greece"], tables=tables)
        self.assertEqual({row["name"]: (row["wins"], row["losses"], row["par"]) for row in ranking["rows"]},
                         {"Greece": (8, 12, round((4 * 0.05 + 16 * 0.5) / 20, 4)), "Rome": (3, 17, round((16 * 0.05 + 4 * 0.5) / 20, 4))})
        self.assertEqual((ranking["spread"]["tested"], ranking["spread"]["clear"]), (0, []))
        # Every civ's games by cohort, for a reader who asks: Mali, which won
        # none and is in no row of the table, is among them.
        played(17, "off", "MALI", 0, 3)
        by_cohort: dict = {}
        ranking = home_rankings.civ_ranking(rows, ["Rome", "Greece"], tables=tables, by_cohort=by_cohort)
        self.assertNotIn("Mali", [row["name"] for row in ranking["rows"]])
        week = "2026-11-16"
        self.assertEqual(by_cohort, {"Rome": {("religion_off", week, None): [16, 1], ("off", week, None): [4, 2]},
                                     "Greece": {("religion_off", week, None): [4, 0], ("off", week, None): [16, 8]}, "Mali": {("off", week, None): [3, 0]}})
        # So with the victory each was told to aim for, the switches alike.
        aims = {tag: {"religion_off": "science", "off": "religious"}[table] for tag, table in tables.items()}
        rows, tables = rows[:-3], dict.fromkeys(tables, "off")
        by_aim = home_rankings.civ_ranking(rows, ["Rome", "Greece"], tables=tables, aims=aims)
        self.assertEqual({row["name"]: row["par"] for row in by_aim["rows"]}, {"Greece": 0.41, "Rome": 0.14})
        together = home_rankings.civ_ranking(rows, ["Rome", "Greece"], tables=tables)
        self.assertEqual({row["name"]: row["par"] for row in together["rows"]}, {"Greece": 0.275, "Rome": 0.275})
        # Without the runs' victories there is no par, and nothing says so.
        bare = home_rankings.civ_ranking(rows, ["Rome", "Greece"])
        self.assertNotIn("spread", bare)
        self.assertNotIn("par", bare["rows"][0])

    def test_the_civ_table_shows_the_winners_and_stops_at_its_length(self):
        rows = [run(f"w{n}", "win", f"CIV_{n:02}", victory="VICTORY_SCORE") for n in range(home_rankings.TOP_CIVS + 3)]
        rows += [run(f"w{n}-again", "win", f"CIV_{n:02}", victory="VICTORY_SCORE") for n in range(2)]
        ranking = home_rankings.civ_ranking(rows, [])
        self.assertEqual(len(ranking["rows"]), home_rankings.TOP_CIVS)
        self.assertEqual(ranking["winners"], home_rankings.TOP_CIVS + 3)
        self.assertEqual([row["name"] for row in ranking["rows"][:3]], ["Civ 00", "Civ 01", "Civ 02"])
        # Civs with >= 10 games rank ahead of tiny 1-0 samples so tested civs
        # are never bumped off the TOP_CIVS slice; limit=None keeps every winner.
        tested = [run(f"t{i}", "win" if i < 2 else "defeat", "TESTED_CIV") for i in range(10)]
        mixed = home_rankings.civ_ranking(rows + tested, [])
        self.assertEqual(mixed["rows"][0]["name"], "Tested Civ")
        unlimited = home_rankings.civ_ranking(rows + tested, [], limit=None)
        self.assertEqual(len(unlimited["rows"]), home_rankings.TOP_CIVS + 4)

    def test_a_civ_reads_under_the_engines_own_name(self):
        names = list(json.loads((ROOT / "data" / "civs.json").read_text(encoding="utf-8")))
        for civ, name in (
            ("CIVILIZATION_GREECE", "Greece"),
            ("CIVILIZATION_GRAN_COLOMBIA", "Gran Colombia"),
            ("CIVILIZATION_OTTOMAN", "Ottomans"),
            ("CIVILIZATION_BABYLON_STK", "Babylon"),
        ):
            self.assertEqual(home_rankings.civ_name(civ, names), name)
            self.assertIn(name, names)
        # A type the engine has no civ for keeps its plain reading.
        self.assertEqual(home_rankings.civ_name("CIVILIZATION_LOST_ATLANTIS", names), "Lost Atlantis")
        self.assertEqual([home_rankings.level(f"DIFFICULTY_{rung.upper()}") for rung in ("settler", "king", "deity")], [1, 5, 8])
        self.assertIsNone(home_rankings.level(None))

    def test_a_void_game_is_left_out_of_the_results_whole(self):
        # 2026-12-16: from #8076 the decider panicked on every live board at
        # war and the seat played on without it. Those games are named in
        # `data/void_games.json`, and every segment of a reloaded one goes.
        rows = [
            run("g1", "win", "GREECE"),
            run("g2", "unfinished", "GREECE"),
            run("g2-cont1", "rival_victory", "GREECE"),
            run("g3", "defeat", "GREECE"),
        ]
        with tempfile.TemporaryDirectory() as scratch:
            clone = pathlib.Path(scratch) / "clone"
            (clone / "data").mkdir(parents=True)
            with_ledger(clone, rows)
            self.assertEqual(home_rankings.results(clone), rows)
            (clone / home_rankings.VOID_GAMES).write_text(
                json.dumps({"voids": [{"why": "decider panic", "games": ["g2"]}, {"games": ["g3"]}]}),
                encoding="utf-8",
            )
            self.assertEqual(home_rankings.results(clone), rows[:1])
            # A file this reader cannot read leaves out nothing.
            (clone / home_rankings.VOID_GAMES).write_text("not json", encoding="utf-8")
            self.assertEqual(home_rankings.results(clone), rows)

    def test_the_void_games_file_names_each_game_once_and_says_why(self):
        told = json.loads((ROOT / home_rankings.VOID_GAMES).read_text(encoding="utf-8"))
        named = [game for entry in told["voids"] for game in entry["games"]]
        self.assertEqual(len(named), len(set(named)))
        for entry in told["voids"]:
            self.assertTrue(entry.get("why"))
            for game in entry["games"]:
                self.assertRegex(game, r"^civvis-t\d+-\d{8}T\d{6}Z$")

    def test_the_results_are_read_off_the_fetched_ledger_branch(self):
        rows = [
            run("g1", "win", "GREECE", victory="VICTORY_CULTURE"),
            run("g2", "rival_victory", "GREECE", victory="VICTORY_TECHNOLOGY"),
        ]
        with tempfile.TemporaryDirectory() as scratch:
            clone = pathlib.Path(scratch) / "clone"
            (clone / "data").mkdir(parents=True)
            (clone / "data" / "civs.json").write_text(json.dumps({"Greece": {}}), encoding="utf-8")
            with_ledger(clone, rows)
            self.assertEqual(home_rankings.results(clone), rows)
            ranking = home_rankings.rankings(clone)["civs"]
            self.assertEqual([(row["name"], row["wins"], row["losses"]) for row in ranking["rows"]], [("Greece", 1, 1)])
            # A clone that never fetched the branch, and a ledger from before
            # the results file, both read as no record: the table stays off.
            bare = pathlib.Path(scratch) / "bare"
            bare.mkdir()
            git(bare, "init", "-q")
            self.assertIsNone(home_rankings.civs(bare))
            tree = git(bare, "mktree", stdin="")
            git(bare, "update-ref", "refs/remotes/origin/ledger", git(bare, "commit-tree", tree, "-m", "runs only"))
            self.assertIsNone(home_rankings.civs(bare))
            # A line this reader cannot count costs the page its civ table
            # and is said; it never stops the script that publishes the site.
            odd = pathlib.Path(scratch) / "odd"
            odd.mkdir()
            with_ledger(odd, [run("g1", "win", "GREECE"), {**run("g2", "win", "GREECE"), "game": ["not", "a", "tag"]}])
            said = io.StringIO()
            with contextlib.redirect_stderr(said):
                self.assertIsNone(home_rankings.civs(odd))
                self.assertEqual(home_rankings.rankings(odd), {"civs": None, "strategies": None, "tournaments": None})
            self.assertIn("could not be ranked", said.getvalue())
        # The publish workflow is what fetches it: the ledger by name, in the
        # step after its checkout. (Until 2026-12-14 the checkout fetched
        # every branch, and this line went on passing afterwards on a comment
        # that says so.)
        workflow = (ROOT / ".github" / "workflows" / "to-test-auto-30.yml").read_text(encoding="utf-8")
        self.assertIn("        run: bash .github/scripts/publish-fetch.sh\n", workflow)
        fetch = (ROOT / ".github" / "scripts" / "publish-fetch.sh").read_text(encoding="utf-8")
        self.assertIn(f'"+refs/heads/{civ6_ladder.LEDGER_BRANCH}:refs/remotes/origin/{civ6_ladder.LEDGER_BRANCH}"', fetch)
        self.assertEqual(home_rankings.RESULTS_REF, f"refs/remotes/origin/{civ6_ladder.LEDGER_BRANCH}:{civ6_ladder.RESULTS_PATH}")

    def test_the_reader_counts_in_the_ladders_own_words(self):
        # `tools/civ6_ladder.py` writes the lines; this file only counts them.
        self.assertEqual(home_rankings.OUTCOMES, list(civ6_ladder.OUTCOMES))
        self.assertLess(home_rankings.LOSSES, set(home_rankings.OUTCOMES))
        line = civ6_ladder.result_row(civ6_ladder.result_entry({
            "tag": "civvis-1-cont2", "finished_utc": "2026-11-19T10:00:00Z", "difficulty": "DIFFICULTY_DEITY",
            "outcome": {"kind": "victory", "won": True, "victory": 3},
            "seat": {"civ": "CIVILIZATION_GREECE", "victory_types": [{"index": 3, "type": "VICTORY_CULTURE"}]},
        }))
        ranking = home_rankings.civ_ranking([line], ["Greece"])
        self.assertEqual(ranking["rows"], [{
            "civ": "CIVILIZATION_GREECE", "name": "Greece", "wins": 1, "losses": 0, "best": 8, "won": ["Lv 8 Culture"],
        }])
        self.assertEqual(ranking["through"], "2026-11-19")

    def test_a_page_with_the_slot_is_filled_and_head_s_pages_have_none(self):
        # No page of head's carries the slot: the lists are drawn from
        # their own pages' records (`elo_page.py`, `civs_page.py`), which
        # take them from here.
        for name, page in PAGES.items():
            self.assertNotIn('id="rankings-data"', page, name)
        data = home_rankings.rankings(ROOT)
        filled = home_rankings.fill(SLOTTED, data)
        slot = home_rankings.SLOT.search(filled)
        self.assertEqual(json.loads(slot[2]), data)
        # Nothing but the slot moved.
        self.assertEqual(home_rankings.SLOT.sub("", filled), home_rankings.SLOT.sub("", SLOTTED))
        # The publish script is what runs it, against the lane's own revision:
        # on Win Analytics and on the home page, which had the slot until
        # 2026-11-23 and 2026-11-22 and still have it in a lane pinned to an
        # older revision.
        publish = (BETA / "publish.sh").read_text(encoding="utf-8")
        self.assertIn('fill home_rankings.py "$out/$research_at/index.html"', publish)
        self.assertIn('fill home_rankings.py "$out/$home_at/index.html"', publish)
        # `fill` runs the lane's own script against the lane's own tree.
        self.assertIn('local script="$source_tree/beta/$1" page="$2"', publish)
        self.assertIn('python3 "$script" "$source_tree" "$page"', publish)
        self.assertNotIn('"$repo_root/beta/home_rankings', publish)

    def test_the_two_rankings_moved_to_elo_rankings_and_civ_analytics(self):
        # Operator 2026-11-22: "move 2 charts on home/ to charts/", then of
        # Win Analytics: "player strategies ranking should be off to the
        # right side of the graphs mentioned above. The winningest civs on
        # the right below the other table". On 2026-11-23 the two lists moved
        # again, each to a page of its own under Charts/: the player
        # strategies first on ELO Rankings, the civ records first on Civ
        # Analytics. Win Analytics keeps its graphs, now across the page.
        for gone in ("rank-strategies", "rank-civs", "rankings-data", "res-lists", "rank-list"):
            self.assertNotIn(gone, CHARTS)
        at = [
            CHARTS.index(piece)
            for piece in ('<div class="res-layout">', '<div class="res-graphs">', 'id="res-kind-self_play"',
                          'id="res-kind-ai-civvis"')
        ]
        self.assertEqual(at, sorted(at))
        self.assertIn(".res-layout { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; align-items: start; min-width: 0; }", CHARTS)
        # The player strategies stand first in ELO Rankings' record. The civ
        # records stood first in Civ Analytics', before the tree of build
        # orders, until 2026-11-24 (operator: "move winngest civs to the
        # bottom"): now last, after capital settlement and the other decisions.
        record = ELO[ELO.index('<div class="elo-record" id="elo-record" hidden>'):]
        self.assertEqual(re.findall(r'<section [^>]*id="([a-z-]+)"', record), ["elo-leaderboard", "elo-over-time"])
        record = CIVS[CIVS.index('<div class="civ-record" id="civ-record" hidden>'):]
        sections = re.findall(r'<section [^>]*id="([a-z0-9-]+)"', record)
        self.assertEqual(sections[-3:], ["civ-civs", "rank-civs", "rank-civs-self"])
        self.assertIn("const civs = data.civs;", CIVS)
        # The Tournaments table stood above the two lists until the operator
        # gave tournaments their own page (2026-11-21: "The tournament tables
        # on home right now can move to Tournaments"). Nothing of it came
        # along but the link to that page (`tournaments_page_test.py`), which
        # was named Experiments from 2026-11-25 to 2026-11-26.
        for gone in ("rank-tournaments", "is-wide", "data.tournaments", "toursShown"):
            for name, page in PAGES.items():
                self.assertNotIn(gone, page, name)
        # A page of Charts/ beside them since 2026-12-20, at charts/tournaments.
        for page in (CHARTS, ELO, CIVS):
            self.assertIn('<a class="site-link sub-link" href="../tournaments/"', page)
        # Every game behind the civ table is one click away, on the branch
        # the table is read from.
        self.assertIn(
            f'href="https://civvis.ai/github/blob/{civ6_ladder.LEDGER_BRANCH}/{civ6_ladder.RESULTS_PATH}"',
            CIVS,
        )
        # And the home page has neither list left, nor their slot. Since
        # 2026-11-27 it has ELO Rankings over its benchmark, drawn from ELO
        # Rankings' own record (`elo_table_test.py`): a table of its own, not
        # the list that moved.
        for gone in ("rankings-data", "rank-civs", "rank-strategies", 'id="rankings"'):
            self.assertNotIn(gone, LANDING)

    def test_the_home_page_is_six_videos_two_to_a_row(self):
        # The top row pairs the single-player view with 11 games in real time.
        tiles = re.findall(
            r'<figure class="watch-tile" id="(watch-[a-z]+)" data-video="([\w-]{11})"( data-start="\d+")?(?: data-tool="[^"]+")?>\s*'
            r"<figcaption><b>([^<]+)</b> (?:<span data-watch-title>([^<]+)</span> )?<a [^>]+>(?:<svg [^>]+><path [^>]+/></svg>)?[^<]+</a></figcaption>\s*"
            r'<a class="watch-poster" href="([^"]+)" aria-label="([^"]+)"((?: target="_blank" rel="noreferrer")?)>\s*'
            r'<img alt="" width="1280" height="720" decoding="async" referrerpolicy="no-referrer" '
            r'src="https://i\.ytimg\.com/vi_webp/([\w-]{11})/hq720\.webp" loading="lazy">',
            LANDING,
        )
        self.assertEqual(
            [(ident, video, label, title) for ident, video, _, label, title, _, _, _, _ in tiles],
            [
                ("watch-pov", "9c8m87e3rCg", "Single player POV", "A full Civ 6 match in 14 seconds"),
                ("watch-selfplay", "ukt5GRNiIFs", "11 games in 90 seconds", "CIVVIS self-play, shown in real time"),
                ("watch-science", "rVDor7Xb4Mg", "Lv 8 Deity Win - France, Science", ""),
                ("watch-culture", "6PCd4R08UPM", "Lv 8 Deity Win - Maya, Culture", ""),
                ("watch-civvis", "U0iwoVTK5q8", "CIVVIS.ai", ""),
                # Named as the site list names it: "AI Debugger" again since
                # 2026-11-28 (operator: "change civvis ai debugger to AI Debugger").
                ("watch-debugger", "6W5t0hcR_N4", "AI Debugger", "Multiverse, Time Travel"),
            ],
        )
        for _, video, _, _, _, _, aria_label, _, picture in tiles:
            self.assertEqual(picture, video)
            self.assertTrue(aria_label.strip())
        # Pressing a video: the two of the site's own tools open the tool,
        # CIVVIS.ai the simulator and the debugger the debugger, as the site
        # list names them, in the same tab; the other four play, or open on
        # YouTube in a new tab (operator 2026-11-27: "for civvis.ai, ai
        # debugger, edge of tomorrow, doctor strange, can we have clicking on
        # the video link to the right tool and a Youtube link maybe where the
        # existing link is, upper right of the video").
        youtube = "https://www.youtube.com/watch?v="
        new_tab = ' target="_blank" rel="noreferrer"'
        self.assertEqual([(ident, poster, tab) for ident, _, _, _, _, poster, _, tab, _ in tiles], [
            ("watch-pov", youtube + "9c8m87e3rCg&amp;t=6s", new_tab),
            ("watch-selfplay", youtube + "ukt5GRNiIFs", new_tab),
            ("watch-science", youtube + "rVDor7Xb4Mg", new_tab),
            ("watch-culture", youtube + "6PCd4R08UPM", new_tab),
            ("watch-civvis", "../", ""),
            ("watch-debugger", "../debugger", ""),
        ])
        tools = re.findall(r'<figure class="watch-tile" id="(watch-[a-z]+)" data-video="[\w-]{11}" data-tool="([^"]+)">', LANDING)
        self.assertEqual(tools, [(ident, poster) for ident, _, _, _, _, poster, _, tab, _ in tiles if not tab])
        # The link at the upper right of a video: the top two lead to
        # CIVVIS Performance, the two victories to the playlist of them, and
        # a tool's video to itself on YouTube, with YouTube's mark.
        more = re.findall(r'<figure class="watch-tile" id="(watch-[a-z]+)".*?<figcaption>.*?<a href="([^"]+)"[^>]*>(<svg [^>]+><path [^>]+/></svg>)?([^<]+)</a></figcaption>', LANDING, re.S)
        self.assertEqual([(ident, href, text, bool(mark)) for ident, href, mark, text in more], [
            ("watch-pov", "../charts/civvis-performance/", "CIVVIS Performance", False),
            ("watch-selfplay", "../charts/civvis-performance/", "CIVVIS Performance", False),
            ("watch-science", "https://www.youtube.com/playlist?list=PLWcKlP8e8iy4", "Lv 8 Deity Wins", False),
            ("watch-culture", "https://www.youtube.com/playlist?list=PLWcKlP8e8iy4", "Lv 8 Deity Wins", False),
            ("watch-civvis", youtube + "U0iwoVTK5q8", "YouTube", True),
            ("watch-debugger", youtube + "6W5t0hcR_N4", "YouTube", True),
        ])
        # The two cut videos are nowhere on the page.
        for gone in ("watch-tomorrow", "watch-strange", "kcDyO_tOpmQ", "11wYuujdddk"):
            self.assertNotIn(gone, LANDING[LANDING.index('<section class="watch"') :])
        # A tool's player takes clicks for itself, so a link to the tool lies
        # over it once it plays, and pressing the picture before then is
        # never turned into playing it here.
        self.assertIn('const tool = tile.dataset.tool || "";', LANDING)
        self.assertIn("        if (tool) return;\n", LANDING)
        self.assertIn('go.className = "watch-go";', LANDING)
        self.assertIn('(tool ? "&controls=0" : "")', LANDING)
        self.assertIn(".watch-go { position: absolute; inset: 0; z-index: 1; border-radius: inherit; }", LANDING)
        # The two games are in the list Thought exercises/ drops down since
        # 2026-11-28, at the addresses they had, with their videos cut.
        for href, name, where in (
            ("../", "CIVVIS", "site-link"),
            ("../debugger", "AI Debugger", "site-link"),
            ("../edge-of-tomorrow", "CIVVIS: Edge of Tomorrow", "site-link sub-link"),
            ("../doctor-strange", "Doctor Strange's CIVVIS", "site-link sub-link"),
        ):
            self.assertRegex(LANDING, rf'<a class="{where}" href="{re.escape(href)}"[^>]*>{re.escape(name)}</a>')
        self.assertNotIn("CIVVIS AI Debugger", LANDING)
        # The single player's game starts 6 seconds in, on the page and on
        # YouTube; the other five start at their start.
        self.assertEqual(
            [(start, poster.endswith("&amp;t=6s")) for _, _, start, _, _, poster, _, _, _ in tiles],
            [(' data-start="6"', True)] + [("", False)] * 5,
        )
        # A tile with no second line is named by its title alone.
        self.assertIn('const second = tile.querySelector("[data-watch-title]");', LANDING)
        self.assertIn('const title = tile.querySelector("b").textContent + (second ? ": " + second.textContent : "");', LANDING)
        self.assertIn('const start = /^[1-9]\\d*$/.test(tile.dataset.start || "") ? tile.dataset.start : "";', LANDING)
        self.assertIn('        poster.href = "https://www.youtube.com/watch?v=" + id + (start ? "&t=" + start + "s" : "");', LANDING)
        # The titles are the largest type under the page's name, and whole.
        self.assertIn(".watch-tile figcaption b { color: #fff; font-size: 20px; font-weight: 700; line-height: 1.3; }", LANDING)
        self.assertIn(".watch-tile figcaption span { order: 3; flex-basis: 100%; min-width: 0; color: var(--text); font-size: 15px; line-height: 1.4; }", LANDING)
        self.assertNotIn("text-overflow", LANDING[LANDING.index(".watch-grid {") : LANDING.index("</style>")])
        # The section has no heading over it (operator: "Drop "watch" title
        # or whatever from this section").
        self.assertIn('<section class="watch" id="watch" aria-label="Videos">\n      <div class="watch-grid">', LANDING)
        for gone in ('id="watch-title"', 'class="watch-title"', "aria-labelledby=\"watch", "watch-head", ">Watch<"):
            self.assertNotIn(gone, LANDING)
        self.assertEqual(LANDING.count('class="watch-tile"'), 6)
        self.assertIn(".watch-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr));", LANDING)
        self.assertIn("@media (max-width: 639px) { .watch-grid { grid-template-columns: minmax(0, 1fr); } }", LANDING)
        # The single player's game is one of the Performance page's records.
        records = performance_page.videos(json.loads((ROOT / performance_page.VIDEOS).read_text(encoding="utf-8"))["videos"])
        self.assertIn("Single Player POV", {v["id"]: v["title"] for v in records}["9c8m87e3rCg"])
        # The videos stay YouTube's (operator 2026-11-21: "website is a fast
        # and light surface layer"): as written a tile is a picture and a
        # link, and the script puts the video's player in the picture's place
        # when the tile is on screen, playing without sound (operator
        # 2026-11-22: "please have the videos autoplay if possible (no
        # audio)"). A picture pressed first plays with its sound.
        markup = LANDING[: LANDING.index("</main>")]
        self.assertNotIn("youtube-nocookie", markup)
        self.assertNotIn("<iframe", markup)
        self.assertIn('const PLAYER = "https://www.youtube-nocookie.com";', LANDING)
        # Every video loops for as long as the page is open (operator
        # 2026-11-23: "please have the vido on the website all loop
        # indefinitely"): YouTube loops a video that is its own playlist.
        self.assertIn(
            'player.src = PLAYER + "/embed/" + id + "?autoplay=1&rel=0&playsinline=1&loop=1&playlist=" + id'
            ' + (muted ? "&mute=1" : "") + (tool ? "&controls=0" : "") + (start ? "&start=" + start + "&enablejsapi=1" : "");',
            LANDING,
        )
        # Its loop comes round to 0 s, so a tile with a start sends its
        # player back there each time round, through the player's messages,
        # and only once it plays again (a seek while it reloads is not taken).
        self.assertIn("if (start) keepStart(player, Number(start));", LANDING)
        keep = LANDING[LANDING.index("const keepStart = "):LANDING.index("const starts = new Map();")]
        self.assertIn('send({ event: "listening", id: player.title, channel: "widget" })', keep)
        self.assertIn("if (event.origin !== PLAYER || event.source !== player.contentWindow) return;", keep)
        self.assertIn("if (info.playerState === -1 || info.playerState === 0) round = true;", keep)
        self.assertIn("if (round && playing && Date.now() - asked > 1000) {", keep)
        self.assertIn('send({ event: "command", func: "seekTo", args: [start, true] });', keep)
        self.assertNotIn("innerHTML", keep)
        self.assertIn("for (const tile of wanted) starts.get(tile)(true);", LANDING)
        self.assertIn("if (seen) { starts.set(tile, play); seen.observe(tile); }", LANDING)
        self.assertIn("play(false);", LANDING)
        # Whoever asked their system for less motion keeps the pictures.
        self.assertIn('const still = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;', LANDING)
        self.assertIn('const seen = !still && "IntersectionObserver" in window && new IntersectionObserver(', LANDING)
        self.assertIn("if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button) return;", LANDING)
        self.assertNotIn("innerHTML", LANDING)

    def test_series_follow_finished_games_in_the_lane_even_when_no_video_exists(self):
        records = home_rankings.series_records(ROOT)
        self.assertEqual([(r["series"], r["level"], r["stars"], r["players"], r["map"]) for r in records], [
            (4, 7, 4, 10, "Pangaea"), (5, 6, 3, 10, "Pangaea"), (3, 6, 3, 6, "Continents"),
            (6, 4, 1, 10, "Pangaea"), (2, 4, 1, 6, "Continents"),
        ])
        self.assertEqual({r["series"]: r["settings"] for r in records}, {
            2: "Firaxis Defaults", 3: "Firaxis Defaults", 4: "CPL FFA", 5: "CPL FFA", 6: "CPL FFA",
        })
        self.assertEqual({r["series"]: (r["speed"], r["victories"], r["barbarians"]) for r in records}, {
            2: ("Online", "All victories", "Barbs on"),
            3: ("Quick", "All victories", "Barbs on"),
            4: ("Online", "No Diplo", "No barbs"),
            5: ("Online", "No Diplo", "No barbs"),
            6: ("Online", "No Diplo", "No barbs"),
        })
        self.assertEqual([(r["version"], r["dates"], r["opponentVersion"]) for r in records if not r["ongoing"]], [
            ("v0.7.16–v0.7.17", "Dec 28, 2026", "v5.224 Beta"),
            ("v0.7.15–v0.7.16", "Dec 26–28, 2026", "v5.222 Beta"),
            ("v0.7.19–v0.7.20", "Dec 30–31, 2026", "v5.227 Beta"),
            ("v0.7.10–v0.7.14", "Dec 23–26, 2026", "v5.222 Beta"),
        ])
        self.assertEqual([r["series"] for r in records if r["ongoing"]], [5])
        self.assertEqual(records[1]["dates"], "Since Dec 28, 2026")
        self.assertTrue(records[1]["version"].startswith("v0.7.17–v"))
        self.assertIn("v5.224 / v5.227", records[1]["opponentVersion"])
        self.assertEqual([(r["wins"], r["losses"]) for r in records if not r["ongoing"]],
                         [(0, 3), (9, 1), (3, 0), (11, 0)])
        log = (ROOT / "docs/SERIES.md").read_text(encoding="utf-8")
        self.assertIn("| Culture | Earliest: a quarter less Tourism needed", log)
        # The introduction describes every series in the comparison table.
        for key, pattern in (("Players", r"^(\d+) CIVVIS, \1 RHAI$"), ("CIVVIS level", r"^4, Prince$")):
            line = next(line for line in log.splitlines() if line.startswith(f"| {key} |"))
            for cell in line.strip("| ").split("|")[1:]:
                self.assertRegex(cell.strip(), pattern)
        series = log.split("### Series 5\n")[1].split("### Series 6\n")[0]
        self.assertIn("Congress", series)
        winners = re.findall(r"^\| \d+ .*?\| (CIVVIS|RHAI)\b", series, re.M)
        self.assertEqual((records[1]["wins"], records[1]["losses"]), (winners.count("CIVVIS"), winners.count("RHAI")))

        with tempfile.TemporaryDirectory() as scratch:
            tree = pathlib.Path(scratch)
            path = tree / "docs" / "SERIES.md"
            path.parent.mkdir()
            # The victory switch is independent of the league preset and barbarians.
            path.write_text(log.replace("| Diplomatic | Diplomatic | Diplomatic |",
                                        "| Diplomatic | none | Diplomatic |"), encoding="utf-8")
            self.assertEqual(home_rankings.series_records(tree)[1], {**records[1], "victories": "All victories"})
            game = f"| {len(winners) + 1} | build | seed | seats | CIVVIS, Culture, turn 120 (no film) |\n"
            path.write_text(log.replace(series, series.rstrip() + "\n" + game + "\n"), encoding="utf-8")
            records[1]["wins"] += 1
            self.assertEqual(home_rankings.series_records(tree), records)
            path.write_text(path.read_text(encoding="utf-8").replace(game, game + game), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "duplicate"):
                home_rankings.series_records(tree)

    def test_home_shows_the_series_above_the_shortcuts_and_links_the_seven_playlists(self):
        from pages_draw_test import browser, opened

        dev = browser(self)
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "home.html"
            page.write_text(LANDING, encoding="utf-8")
            self.assertEqual(home_rankings.main(["home_rankings.py", str(ROOT), str(page)]), 0)
            rows = json.loads(home_rankings.SERIES_SLOT.search(page.read_text(encoding="utf-8"))[2])
            for width in (305, 390, 560, 760, 900, 1060, 1280):
                opened(dev, f"{page.as_uri()}?{width}", width, phone=width < 760)
                shown = dev.evaluate(r"""(() => {
                  const s = document.getElementById('series');
                  return {
                    fits: s.offsetHeight > 0 && s.getBoundingClientRect().bottom <= document.querySelector('.start-here').getBoundingClientRect().top
                      && [...s.querySelectorAll('*'), s].every(x => !x.clientWidth || x.scrollWidth <= x.clientWidth + 1),
                    total: s.querySelector('.series-total').innerText,
                    title: s.querySelector('h2').innerText,
                    columns: [...s.querySelectorAll('thead th')].map(th => th.innerText.split('\n').join(' ')),
                    description: s.querySelector('.series-head .series-description').innerText,
                    note: s.querySelector('.series-key p').innerText,
                    noDiplo: [...s.querySelectorAll('.series-rules strong')].map(el => el.closest('tr').querySelector('b').innerText),
                    records: [...s.querySelectorAll('.series-results tr')].map(tr => [
                      tr.querySelector('b').innerText, tr.querySelector('.series-active').offsetHeight > 0,
                      ...[...tr.cells].slice(1, -1).map(cell => cell.offsetHeight && cell.innerText)]),
                    archives: [...s.querySelectorAll('.series-archives tr')].map(tr =>
                      [...tr.cells].slice(0, -1).map(cell => cell.offsetHeight && cell.innerText)),
                    links: [...s.querySelectorAll('a[href*="youtube.com"]')].map(a => a.href)
                  };
                })()""")
                self.assertTrue(shown["fits"], width)
                wins, total = sum(r["wins"] for r in rows), sum(r["wins"] + r["losses"] for r in rows)
                self.assertEqual(shown["title"], "CIVVIS vs Other Top AI Opponents")
                self.assertEqual(shown["total"], f"{wins} wins in {total} games vs RHAI")
                self.assertEqual(shown["columns"], [
                    "SERIES", "CIVVIS VERSION GAME DATES", "OPPONENT", "OPPONENT DIFFICULTY",
                    "CHEAT RATING", "SETTINGS", "CIVVIS W–L", "WIN RATE", "YOUTUBE"])
                self.assertEqual(shown["description"], "CIVVIS plays all series at Lv 4 Prince with no AI bonuses. "
                                 "Half the seats are CIVVIS AI players and half the seats are RHAI players.")
                self.assertEqual(shown["noDiplo"], ["4", "5", "6"])
                self.assertIn("No Diplo turns off Diplomatic Victory. The World Congress still meets.", shown["note"])
                self.assertIn("25% less Tourism per visitor", shown["note"])
                self.assertEqual(shown["records"], [
                    [str(r["series"]), r["ongoing"], f"{r['version']}\n{r['dates']}", f"RHAI\n{r['opponentVersion']}",
                     f"Lv {r['level']} {r['difficulty']}", "★" * r["stars"],
                     f"{r['settings']}\n{r['players']}P · {r['map']} · {r['speed']}\n{r['victories']} · {r['barbarians']}",
                     f"{r['wins']}–{r['losses']}", f"{int(100 * r['wins'] / (r['wins'] + r['losses']) + .5)}%"]
                    for r in rows])
                self.assertEqual(shown["archives"], [
                    ["Deity wins", "Video dates\nNov–Dec 2026", "Firaxis\nAll six victory types", "Lv 8 Deity",
                     "★★★★", "6P · Continents\n2P · Pangaea", "Selected wins"],
                    ["Archive", "Video dates\nAug–Nov 2026", "Firaxis", "Lv 1–7\nSettler to Immortal",
                     "0–3 ★", "Various maps", "Selected games"],
                ])
                self.assertEqual(shown["links"], ["https://www.youtube.com/" + target for target in (
                    "playlist?list=PLc7LyQ8hb0Es", "playlist?list=PLStlJHLSl0ZY", "playlist?list=PLJHTWO7j-qpY",
                    "playlist?list=PLKTlu_X5Laeo", "watch?v=O1Krd3ulljA&list=PLFgHzFIVy5gw",
                    "playlist?list=PLWcKlP8e8iy4", "playlist?list=PLecirlzIUSSo")])

    def test_publishing_keeps_the_featured_video_independent_of_the_single_game_record(self):
        self.assertNotIn('id="home-videos"', LANDING)
        self.assertNotIn("iHlUWPIqr5g", LANDING)
        with tempfile.TemporaryDirectory() as scratch, contextlib.redirect_stderr(io.StringIO()):
            source = pathlib.Path(scratch)
            page = source / "index.html"
            records = source / performance_page.VIDEOS
            records.parent.mkdir(parents=True)
            records.write_text(json.dumps({"videos": [{
                "video": "https://www.youtube.com/watch?v=aaaaaaaaaaa", "seconds": 5, "title": "A faster game",
            }]}), encoding="utf-8")
            page.write_text(LANDING, encoding="utf-8")
            self.assertEqual(home_rankings.main(["home_rankings.py", scratch, str(page)]), 0)
            self.assertEqual(page.read_text(encoding="utf-8"), LANDING)

            # Older versions of Home can still ask for the fastest single game.
            old = '<script type="application/json" id="home-videos">null</script>'
            page.write_text(old, encoding="utf-8")
            self.assertEqual(home_rankings.main(["home_rankings.py", scratch, str(page)]), 0)
            self.assertEqual(json.loads(home_rankings.VIDEOS_SLOT.search(page.read_text(encoding="utf-8"))[2]),
                             {"fastest": {"id": "aaaaaaaaaaa", "title": "A faster game", "time": "5 seconds", "short": "5s"}})
            records.unlink()
            self.assertIsNone(home_rankings.videos(source))

    def test_the_firaxis_benchmark_stands_at_the_bottom_of_tournaments_as_win_analytics_has_it(self):
        # Moved from Home to the bottom of Tournaments on 2026-12-13.
        # Home opens on the series, then the ELO Leaderboard, play modes,
        # game counts and six videos.
        home_main = LANDING[LANDING.index('<main class="shell">'):LANDING.index("</main>")]
        self.assertEqual(re.findall(r"<section [^>]*\bid=\"([\w-]+)\"", home_main), ["series", "elo", "games", "watch"])
        self.assertNotIn('id="bench"', LANDING)
        self.assertNotIn('id="home-benchmark"', LANDING)

        # Tournaments places the Firaxis Civ 6 AI benchmark at the bottom,
        # after Self-play tournaments and before </main>.
        tour_main = TOURNAMENTS[TOURNAMENTS.index('<main class="shell">'):TOURNAMENTS.index("</main>")]
        self.assertLess(
            tour_main.index('<section class="tour-section self-play" id="self-play"'),
            tour_main.index('<section class="res-block tour-win-rates" id="bench" aria-labelledby="res-title-tourney" hidden>'),
        )
        section = tour_main[tour_main.index('<section class="res-block tour-win-rates" id="bench"'):]
        bare = lambda text: [line.strip() for line in text.strip().split("\n")]  # noqa: E731
        # The benchmark keeps Win Analytics' section header and table
        # structure, with qualifiers first in its Continents table titles.
        for line in (
            '<h2 class="res-side-title" id="res-title-tourney">Firaxis Civ 6 AI benchmark: win rate by level</h2>',
            '<p class="res-counted" id="res-counted-tourney">Tournament games against Civilization VI&#8217;s own AI.</p>',
        ):
            self.assertIn(line, section)
            self.assertIn(line, CHARTS)
        pair = '<div class="res-bench-pair">'
        theirs = CHARTS[CHARTS.index(pair) : CHARTS.index('<details class="fine">', CHARTS.index(pair))]
        ours = section[section.index(pair) : section.index("</section>")]
        title = re.compile(r'(<h3 class="res-bench-title" id="res-title-rates-([\w-]+)">)([^<]+) (?=<small)')
        self.assertEqual(bare(title.sub(r"\1", ours)), bare(title.sub(r"\1", theirs)))
        self.assertEqual(
            [(match[2], match[3]) for match in title.finditer(ours)],
            [
                ("on", "6P Continents Online"),
                ("off", "No Diplo, 6P Continents Online"),
                ("religion_off", "No Diplo or Religion, 6P Continents Online"),
                ("duel", "2P Pangaea Online, only Domination, Score"),
            ],
        )
        for page in (TOURNAMENTS, CHARTS):
            self.assertNotIn("res-bench-par", page)
            self.assertNotIn("Expected win rate", page)
            self.assertIn('<p class="res-scale-key">', page)
            self.assertIn("Par (16.7% in 6P · 50% in 2P)", page)
        self.assertEqual(ours.count("<table"), 4)
        for page in (TOURNAMENTS, CHARTS):
            self.assertIn(".res-bench-pair { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px; min-width: 0; }", page)
            self.assertIn("@media (max-width: 859px) { .res-bench-pair { grid-template-columns: minmax(0, 1fr); } }", page)
            self.assertEqual(len(re.findall(r"\.res-bench-pair\b[^{]*\{[^}]*grid-template-columns", page)), 2)
            self.assertNotIn("repeat(4,", page)
            self.assertNotIn("min-width: 1700px", page)
        self.assertLess(ours.index('id="res-rates-on"'), ours.index('id="res-rates-off"'))
        self.assertLess(ours.index('id="res-rates-off"'), ours.index('id="res-rates-religion_off"'))
        self.assertLess(ours.index('id="res-rates-religion_off"'), ours.index('id="res-rates-duel"'))
        self.assertEqual(
            next(match[3] for match in title.finditer(ours) if match[2] == "duel"),
            next(match[3] for match in title.finditer(theirs) if match[2] == "duel"),
        )
        # How the games are counted stays on Win Analytics, a link away.
        self.assertIn('<p class="tour-win-rates-more"><a href="../win-analytics/">Win Analytics</a></p>', section)
        self.assertNotIn("<details", section)
        # The look is that page's too: every rule of the copy is a line of
        # its stylesheet, and no rule of its benchmark is missing here.
        style = TOURNAMENTS[TOURNAMENTS.index("<style>") : TOURNAMENTS.index("</style>")]
        copied = style[style.index("  .res-block { display: grid;") : style.index("  /* This page's own: the room over the benchmark")]
        theirs = CHARTS[CHARTS.index("<style>") : CHARTS.index("</style>")]
        rules = [line for line in copied.split("\n") if line.strip()]
        self.assertGreater(len(rules), 30)
        for line in rules:
            if line.strip() == ".res-block[hidden] { display: none; }":
                self.assertIn(".res-block[hidden] { display: none; }", theirs)
                continue
            self.assertIn("\n" + line + "\n", theirs, line.strip())
        for line in theirs.split("\n"):
            if re.match(r"\s*(@media [^{]+\{ )?\.res-(rates|bench)", line):
                self.assertIn("\n" + line + "\n", style, line.strip())
        # And the drawing: the shade of a cell against the 1/6 par, the
        # words of a rate, and the loop that fills the four tables are that
        # page's own lines.
        bench_script = TOURNAMENTS[TOURNAMENTS.index('<script type="application/json" id="home-benchmark">'):]
        def cut(page: str, start: str, end: str) -> list[str]:
            at = page.index(start)
            return bare(page[at : page.index(end, at) + len(end)])
        for start, end in (
            ("const PAR = 1 / 6,", '"#fff" : "#101820" };\n    };'),
            ("const el = (tag, cls, text) => {", "return node;\n    };"),
            ("const fmt = (n) =>", ";"),
            ("const pct = (x) =>", '"%");'),
            ("const day = (iso) =>", "};"),
            ("const count = (n, one, many) =>", '.replace("Z", " UTC");'),
            ('for (const name of ["on", "off", "religion_off", "duel"]) {', "body.append(tr);"),
        ):
            self.assertEqual(cut(bench_script, start, end), cut(CHARTS, start, end), start)
        self.assertNotIn("innerHTML", bench_script)
        self.assertIn("if (!section || !BENCH || !BENCH.tables) return;", bench_script)
        self.assertIn("section.hidden = false;", bench_script)
        self.assertLess(
            TOURNAMENTS.index('<script type="application/json" id="home-benchmark">null</script>'),
            TOURNAMENTS.index("</body>"),
        )
        publish = (BETA / "publish.sh").read_text(encoding="utf-8")
        self.assertIn('  fill home_rankings.py "$out/$tournaments_at/index.html"\n', publish)

    def test_the_benchmark_s_record_is_the_one_win_analytics_is_given(self):
        self.assertEqual(TOURNAMENTS.count('<script type="application/json" id="home-benchmark">null</script>'), 1)
        rates = research_page.tournament_rates(ROOT, home_rankings.results(ROOT))
        shown = home_rankings.benchmark(ROOT)
        if rates is None:
            # A clone without the run ledger: no record, and the section
            # stays hidden.
            self.assertIsNone(shown)
        else:
            self.assertEqual({key: value for key, value in shown.items() if key != "rungs"}, rates)
            self.assertEqual(sorted(shown["tables"]), ["duel", "off", "on", "religion_off"])
        # Whatever the ledger holds: the record as it is, and with it the
        # levels' names, which Win Analytics has from its level picker.
        record = {"to": "2026-11-24 20:18Z", "days": [1, 3, 7, 30], "games": 4, "tables": {
            name: {"games": games, "levels": [{"level": level, "windows": [{"days": days, "games": games, "wins": 1} for days in (1, 3, 7, 30)]} for level in levels]}
            for name, games, levels in (("on", 2, (8, 7, 6, 5, 4)), ("off", 1, (8, 7, 6, 5, 4)), ("religion_off", 1, (8, 7, 6)))
        }}
        with unittest.mock.patch.object(research_page, "tournament_rates", return_value=record):
            shown = home_rankings.benchmark(ROOT)
            self.assertEqual(shown, {**record, "rungs": {"8": "Deity", "7": "Immortal", "6": "Emperor", "5": "King", "4": "Prince"}})
            for level, name in shown["rungs"].items():
                self.assertRegex(CHARTS, rf'data-level="{level}" data-rung="{name}"')
            with tempfile.TemporaryDirectory() as scratch:
                page = pathlib.Path(scratch) / "index.html"
                page.write_text(TOURNAMENTS, encoding="utf-8")
                with contextlib.redirect_stderr(io.StringIO()) as said:
                    self.assertEqual(home_rankings.main(["home_rankings.py", str(ROOT), str(page)]), 0)
                self.assertIn("the Firaxis AI benchmark", said.getvalue())
                self.assertEqual(json.loads(home_rankings.BENCHMARK_SLOT.search(page.read_text(encoding="utf-8"))[2]), shown)
        with unittest.mock.patch.object(research_page, "tournament_rates", return_value=None):
            self.assertIsNone(home_rankings.benchmark(ROOT))
            with tempfile.TemporaryDirectory() as scratch:
                page = pathlib.Path(scratch) / "index.html"
                page.write_text(TOURNAMENTS, encoding="utf-8")
                with contextlib.redirect_stderr(io.StringIO()) as said:
                    self.assertEqual(home_rankings.main(["home_rankings.py", str(ROOT), str(page)]), 0)
                self.assertIn("no Firaxis AI benchmark", said.getvalue())
                self.assertIsNone(json.loads(home_rankings.BENCHMARK_SLOT.search(page.read_text(encoding="utf-8"))[2]))
        # Win Analytics is given the same function's answer.
        source = (BETA / "research_page.py").read_text(encoding="utf-8")
        self.assertIn('out["tournament_rates"] = tournament_rates(source, rows)', source)

    def test_each_ai_mod_has_the_benchmark_s_tables_of_its_own_games(self):
        # Operator 2026-12-15: "please make sure you are updating the website
        # civvis.ai wins tables with your elo results as well as the elo
        # stuff". The games are the ones the ELO Rankings read for the mods'
        # rows, and each mod's tables count its own games alone.
        import datetime

        import elo_page

        at = datetime.datetime(2026, 12, 14, 12, 0)
        games = [
            {"at": at, "level": 8, "won": True, "table": "on", "mod": "ai-plus"},
            {"at": at - datetime.timedelta(days=3), "level": 8, "won": False, "table": "on", "mod": "ai-plus"},
            {"at": at, "level": 4, "won": True, "table": "duel", "mod": "rhai"},
            # A table no benchmark table lists, a level none lists, and a
            # game against Civilization VI's own AI in the mods' series: none
            # is in any mod's record.
            {"at": at, "level": 8, "won": True, "table": None, "mod": "rhai"},
            {"at": at, "level": 2, "won": True, "table": "on", "mod": "rhai"},
            {"at": at, "level": 8, "won": True, "table": "on", "mod": None},
        ]
        rows = [{"tag": "civvis-t12-20261214T120000Z"}]
        with unittest.mock.patch.object(elo_page, "benchmark_games", return_value=[]), \
                unittest.mock.patch.object(elo_page, "mod_games", return_value=games) as read:
            shown = home_rankings.mod_benchmark(ROOT, rows)
        self.assertIs(read.call_args.args[1], rows)
        # Benchmark-series mod games (e.g. T11 games against an AI mod) are
        # included alongside `mod_games`, matching `elo_page.record`.
        t11_mod = [{"at": at, "level": 5, "won": True, "table": "on", "mod": "real-strategy"}]
        with unittest.mock.patch.object(elo_page, "benchmark_games", return_value=t11_mod), \
                unittest.mock.patch.object(elo_page, "mod_games", return_value=games):
            with_t11 = home_rankings.mod_benchmark(ROOT, rows)
        self.assertEqual([entry["mod"] for entry in with_t11["mods"]], ["real-strategy", "rhai", "ai-plus"])
        self.assertEqual(with_t11["games"], 4)
        # In the ELO Rankings' order, a mod with no game left out.
        self.assertEqual([entry["mod"] for entry in shown["mods"]], ["rhai", "ai-plus"])
        self.assertEqual([entry["name"] for entry in shown["mods"]], [elo_page.MODS["rhai"], elo_page.MODS["ai-plus"]])
        plus = shown["mods"][1]
        own = research_page.win_rates([(game["at"], game["level"], game["won"], game["table"]) for game in games[:2]])
        self.assertEqual({key: value for key, value in plus.items() if key not in ("mod", "name")}, own)
        self.assertEqual(sorted(plus["tables"]), ["duel", "off", "on", "religion_off"])
        deity = next(row for row in plus["tables"]["on"]["levels"] if row["level"] == 8)
        self.assertEqual([(w["days"], w["games"], w["wins"]) for w in deity["windows"]],
                         [(2, 1, 1), (7, 2, 1), (30, 2, 1), (None, 2, 1)])
        self.assertEqual(shown["mods"][0]["games"], 1)
        self.assertEqual(shown["games"], 3)
        self.assertEqual(shown["to"], "2026-12-14 12:00Z")
        self.assertEqual(shown["rungs"], {"8": "Deity", "7": "Immortal", "6": "Emperor", "5": "King", "4": "Prince"})
        # Filled into Tournaments' own slot, and nowhere when there is none.
        with unittest.mock.patch.object(home_rankings, "mod_benchmark", return_value=shown), \
                unittest.mock.patch.object(home_rankings, "benchmark", return_value=None):
            with tempfile.TemporaryDirectory() as scratch:
                page = pathlib.Path(scratch) / "index.html"
                page.write_text(TOURNAMENTS, encoding="utf-8")
                with contextlib.redirect_stderr(io.StringIO()) as said:
                    self.assertEqual(home_rankings.main(["home_rankings.py", str(ROOT), str(page)]), 0)
                self.assertIn("the AI mods' win rates", said.getvalue())
                self.assertEqual(json.loads(home_rankings.MOD_BENCHMARK_SLOT.search(page.read_text(encoding="utf-8"))[2]), shown)
        for none in ([], [game for game in games if game["mod"] is None]):
            with unittest.mock.patch.object(elo_page, "benchmark_games", return_value=[]), \
                    unittest.mock.patch.object(elo_page, "mod_games", return_value=none):
                self.assertIsNone(home_rankings.mod_benchmark(ROOT, rows))
        self.assertIsNone(home_rankings.mod_benchmark(ROOT, []))
        with unittest.mock.patch.object(elo_page, "benchmark_games", return_value=[]), \
                unittest.mock.patch.object(elo_page, "mod_games", side_effect=OSError("no ledger")), \
                contextlib.redirect_stderr(io.StringIO()):
            self.assertIsNone(home_rankings.mod_benchmark(ROOT, rows))

    def test_tournaments_draws_the_ai_mods_tables_as_it_draws_the_benchmark(self):
        self.assertEqual(TOURNAMENTS.count('<script type="application/json" id="mod-benchmark">null</script>'), 1)
        for name, page in PAGES.items():
            if name != "tournaments":
                self.assertNotIn('id="mod-benchmark"', page, name)
        # Under the benchmark, hidden until a record is drawn.
        self.assertLess(TOURNAMENTS.index('id="bench"'), TOURNAMENTS.index('id="bench-mods"'))
        self.assertIn('<section class="res-block tour-win-rates" id="bench-mods" aria-labelledby="res-title-mods" hidden>', TOURNAMENTS)
        script = TOURNAMENTS[TOURNAMENTS.index('<script type="application/json" id="mod-benchmark">'):]
        script = script[: script.index("</script>", script.index("<script>"))]
        self.assertLess(
            TOURNAMENTS.index('<script type="application/json" id="mod-benchmark">null</script>'),
            TOURNAMENTS.index("</body>"),
        )
        self.assertNotIn("innerHTML", script)
        # The same cells as the benchmark's: the shade against its par, the
        # words of a rate and the loop over a table's levels.
        bench = TOURNAMENTS[TOURNAMENTS.index('<script type="application/json" id="home-benchmark">'):]

        def cut(page: str, start: str, end: str) -> list[str]:
            at = page.index(start)
            return [line.strip() for line in page[at : page.index(end, at) + len(end)].strip().split("\n")]

        for start, end in (
            ("const PAR = 1 / 6,", ";"),
            ("const MIN_GAMES =", ";"),
            ("const shade = (rate, par = PAR) => {", '"#fff" : "#101820" };\n    };'),
            ("const pct = (x) =>", '"%");'),
            ("for (const row of Array.isArray(table.levels)", "body.append(tr);"),
        ):
            self.assertEqual(cut(script, start, end), cut(bench, start, end), start)
        # Every table it copies its title and column heads from is there.
        for name in ("on", "off", "religion_off", "duel"):
            self.assertIn(f'id="res-title-rates-{name}"', TOURNAMENTS)
            self.assertIn(f'id="res-rates-{name}"', TOURNAMENTS)
        self.assertIn('for (const mod of MODS.mods) {', script)
        self.assertIn("section.hidden = !holder.children.length;", script)
        self.assertIn("No-cheat CIVVIS vs. <cite>Civilization VI</cite>&#8217;s built-in AI", TOURNAMENTS)
        self.assertIn("Standard RHAI builds (v3.2.8, v5.222 Beta) add extra AI-only bonuses", TOURNAMENTS)
        self.assertIn("+1\\u2605 extra AI-only bonuses", script)

    def test_github_and_youtube_stand_out_and_youtube_links_to_the_channel(self):
        for name, page in PAGES.items():
            self.assertIn("<span>GitHub <small>Everything open source, free</small></span>", page, name)
            self.assertRegex(
                page,
                r'<a class="utility-link is-github" href="https://civvis\.ai/github" target="_blank" rel="noreferrer">',
                name,
            )
            self.assertRegex(
                page,
                r'<a class="utility-link is-youtube" href="https://www\.youtube\.com/@civvis" target="_blank" rel="noreferrer">'
                r"\s*<svg[^>]*>.*?</svg>\s*YouTube\s*</a>",
                name,
            )
            self.assertNotIn("Dev Progress", page, name)
            self.assertIn(".utility-link.is-github { border-color: var(--accent); background: var(--action-bg); }", page, name)
            self.assertIn(".utility-link.is-youtube { border-color: var(--yt-edge); background: var(--yt); }", page, name)
            self.assertIn(
                ".utility-nav { display: flex; flex-wrap: wrap; align-items: stretch; justify-content: flex-end; gap: 8px; margin-left: auto; }",
                page,
                name,
            )
            self.assertNotIn("align-items: flex-start; justify-content: flex-end", page, name)
            if name == "landing":
                continue  # Home fits the buttons beside the site links.
            # When the utility row drops under the title it aligns flush-left
            # before becoming a 2-over-1 grid on narrow tablets and 1 column on phones.
            self.assertIn(
                "  @media (max-width: 979px) {\n"
                "    .utility-nav { flex: 1 0 100%; justify-content: flex-start; margin-left: 0; }\n"
                "  }\n",
                page,
                name,
            )
            self.assertIn(
                "  @media (max-width: 759px) {\n"
                "    .utility-nav { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); flex: 1 0 100%; margin-left: 0; }\n"
                "    .utility-nav > .utility-link { justify-content: center; }\n"
                "    .utility-nav > #report-open,\n"
                "    .utility-nav > .utility-link:last-child { grid-column: 1 / -1; }\n",
                page,
                name,
            )
            self.assertIn("  @media (max-width: 559px) {\n    .utility-nav { grid-template-columns: minmax(0, 1fr); }\n  }\n", page, name)
            self.assertNotIn("watch-list", page, name)

    def test_the_page_lists_no_heuristic_genes(self):
        # The home page once carried the head of the gene ranking under the
        # strategies. Neither the page nor the slot it is filled from has
        # one now: no card, no reader, no style or script left behind.
        self.assertEqual(sorted(home_rankings.rankings(ROOT)), ["civs", "strategies", "tournaments"])
        self.assertFalse(hasattr(home_rankings, "genes"))
        self.assertEqual(re.findall(r'id="(rank-[a-z]+)"', CHARTS), [])
        self.assertEqual(re.findall(r'id="(rank-[a-z]+)"', ELO), [])
        self.assertEqual(re.findall(r'id="(rank-[a-z]+)"', CIVS), ["rank-civs"])
        for page in (CHARTS.lower(), ELO.lower(), CIVS.lower()):
            for gone in ("heuristic gene", "gene_heuristic_ranking", "data.genes", "is-gene", "is-off", "rank-stack", "has-civs"):
                self.assertNotIn(gone, page)
        # A lane pinned to a revision whose page still has the gene card is
        # published by this script too, and its card stays empty and hidden:
        # that page shows a list only when the slot holds its key.
        self.assertNotIn("genes", json.loads(home_rankings.SLOT.search(
            home_rankings.fill(SLOTTED, home_rankings.rankings(ROOT)))[2]))

    def test_a_tournament_is_series_of_finished_games_newest_first(self):
        spec = {"name": "Lv 8 Deity series", "conditions": "Lv 8 6P Continents Online",
                "start": "civvis-20261119T184500Z", "series_size": 3,
                "match": {"difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua"}}
        on = {"players": 6, "map": "Continents.lua"}
        rows = [
            run("civvis-20261119T180000Z", "win", "ROME", **on),            # before the start
            run("civvis-20261119T190000Z", "abandoned", "ROME", utc="2026-11-19T19:10:00Z", **on),
            run("civvis-20261119T191500Z", "rival_victory", "GAUL", utc="2026-11-19T19:25:00Z", **on),
            run("civvis-20261119T191500Z-cont1", "win", "GAUL", utc="2026-11-19T19:40:00Z", **on),  # best run counts
            run("civvis-20261119T194500Z", "unfinished", None, players=None, map=None),           # never seated
            run("civvis-20261119T195000Z", "win", "KOREA", utc="2026-11-19T20:05:00Z", **on),
            run("civvis-20261119T201000Z", "defeat", "MALI", utc="2026-11-19T20:20:00Z", **on),
            run("civvis-20261119T202000Z", "win", "MALI", utc="2026-11-19T20:30:00Z", players=4, map="Pangaea.lua"),
        ]
        series = home_rankings.tournament_series(rows, [spec])
        self.assertEqual([(s["id"], s["series"], s["games"], s["wins"], s["losses"]) for s in series],
                         [(2, 2, 1, 0, 1), (1, 1, 3, 2, 1)])
        self.assertEqual(series[1]["start"], "2026-11-19 19:00Z")
        self.assertEqual(series[1]["end"], "2026-11-19 20:05Z")
        self.assertIsNone(series[0]["end"])                    # a series still being played
        self.assertEqual(series[0]["conditions"], "Lv 8 6P Continents Online")
        self.assertEqual([s["note"] for s in series], ["", ""])  # no note, an empty Notes cell
        self.assertIsNone(home_rankings.tournament_series([], [spec]))

    def test_an_end_closes_a_definition_and_the_next_one_counts_on(self):
        # Operator 2026-11-19 ~21:20Z: "Turn the ongoing tournament into a 100
        # game tournament": the 10-game definition ends where the 100-game one
        # starts, and the ids run on across both.
        match = {"difficulty": "DIFFICULTY_DEITY", "players": 6, "map": "Continents.lua"}
        tens = {"name": "tens", "conditions": "c", "start": "civvis-20261119T180000Z",
                "end": "civvis-20261119T200000Z", "series_size": 2, "match": match,
                "note": "Scrapped: random civ, random strategy."}
        hundreds = {"name": "hundreds", "conditions": "c", "start": "civvis-20261119T200000Z",
                    "series_size": 5, "match": match}
        on = {"players": 6, "map": "Continents.lua"}
        rows = [run(f"civvis-20261119T{h:02d}{m:02d}00Z", outcome, "ROME", utc=f"2026-11-19T{h:02d}:{m + 5:02d}:00Z", **on)
                for h, m, outcome in ((18, 0, "win"), (18, 30, "defeat"), (19, 0, "defeat"),
                                      (20, 0, "rival_victory"), (20, 30, "win"), (21, 0, "defeat"))]
        series = home_rankings.tournament_series(rows, [tens, hundreds])
        self.assertEqual([(s["id"], s["tournament"], s["games"], s["size"], s["wins"], s["losses"], s["end"] is None)
                          for s in series],
                         [(3, "hundreds", 3, 5, 1, 2, True), (2, "tens", 1, 2, 0, 1, False), (1, "tens", 2, 2, 1, 1, False)])
        # The short series the `end` closed has an end date: its last game's.
        self.assertEqual(series[1]["end"], "2026-11-19 19:05Z")
        # Operator 2026-11-20: "tournament 2 was scraped. (can add a notes
        # col)": a definition's note rides on every one of its series.
        self.assertEqual([s["note"] for s in series], ["", "Scrapped: random civ, random strategy.",
                                                        "Scrapped: random civ, random strategy."])

    def test_a_table_owning_a_tag_prefix_does_not_close_the_series_it_interrupts(self):
        # Operator 2026-11-21: Tournament 6 is a hotseat table tagged
        # `civvis-t6-...`; the single-seat definition ends at "civvis-t" and
        # stays open until a game past that end is played after its last one.
        match = {"players": 6, "map": "Continents.lua"}
        seat = {"name": "seat", "conditions": "c", "start": "civvis-20261120T000000Z",
                "end": "civvis-t", "series_size": 3, "match": match}
        table = {"name": "table", "conditions": "c", "start": "civvis-t6-", "end": "civvis-t7-",
                 "series_size": 2, "match": match}
        on = {"players": 6, "map": "Continents.lua"}
        rows = [run("civvis-20261120T010000Z", "win", "ROME", utc="2026-11-20T01:10:00Z", **on),
                run("civvis-20261120T020000Z", "defeat", "ROME", utc="2026-11-20T02:10:00Z", **on)]
        series = home_rankings.tournament_series(rows, [seat, table])
        self.assertEqual([(s["tournament"], s["games"], s["end"]) for s in series], [("seat", 2, None)])
        rows.append(run("civvis-t6-20261120T030000Z", "win", "GAUL", utc="2026-11-20T03:10:00Z", **on))
        series = home_rankings.tournament_series(rows, [seat, table])
        self.assertEqual([(s["id"], s["tournament"], s["games"], s["end"] is None) for s in series],
                         [(2, "table", 1, True), (1, "seat", 2, False)])

    def test_an_indefinite_tournament_never_fills_and_a_tournament_between_its_games_pauses_it(self):
        # Operator 2026-11-22: "please add an indefinite tourney - whenever we
        # have no other tourney, we run lv 6, lv 7, lv 8 (x 2) games".
        on = {"players": 6, "map": "Continents.lua"}
        bench = {"name": "bench", "conditions": "c", "start": "civvis-t7-", "end": "civvis-t8-",
                 "indefinite": True, "match": on}
        later = {"name": "later", "conditions": "c", "start": "civvis-t8-", "end": "civvis-t9-",
                 "series_size": 2, "match": on}
        rows = [run(f"civvis-t7-20261122T{h:02d}0000Z", "win" if h % 3 else "rival_victory", "ROME",
                    utc=f"2026-11-22T{h:02d}:40:00Z", **on) for h in range(12)]
        rows.append(run("civvis-t8-20261122T120000Z", "win", "GAUL", utc="2026-11-22T12:40:00Z", **on))
        rows.append(run("civvis-t7-20261122T130000Z", "win", "MALI", utc="2026-11-22T13:40:00Z", **on))
        series = home_rankings.tournament_series(rows, [bench, later])
        self.assertEqual([(s["id"], s["tournament"], s["games"], s["size"], s["end"]) for s in series],
                         [(2, "later", 1, 2, None), (1, "bench", 13, None, None)])
        self.assertEqual(series[1]["wins"], 9)
        # Before its first game it is one tournament still to come, not ten.
        self.assertIsNone(home_rankings.tournament_series([], [bench]))

    def test_the_benchmark_s_third_category_is_counted_apart_by_its_victory_switches(self):
        # Operator 2026-11-27: "add a third category to the tournament for lv
        # 8 deity no diplo no religion". Its games are tagged as the
        # benchmark's are; only the run summary's switches tell them apart,
        # and the benchmark's count took them as its own (547 games where
        # its own were about 443, 2026-11-29).
        on = {"players": 6, "map": "Continents.lua"}
        third = {"name": "third", "conditions": "c", "start": "civvis-t7-20261127T060000Z", "end": "civvis-t8-",
                 "indefinite": True, "match": {**on, "difficulty": "DIFFICULTY_DEITY"},
                 "victories": {"diplomatic": False, "religious": False}}
        bench = {"name": "bench", "conditions": "c", "start": "civvis-t7-", "end": "civvis-t8-",
                 "indefinite": True, "match": on, "victories": {"religious": True}, "categories": [third]}
        later = {"name": "later", "conditions": "c", "start": "civvis-t8-", "end": "civvis-t9-",
                 "series_size": 2, "match": on}
        game = lambda tag, outcome, hour: run(tag, outcome, "ROME", utc=f"2026-11-27T{hour:02d}:40:00Z", **on)
        rows = [
            game("civvis-t7-20261126T050000Z", "win", 5),             # before the category: no switches said
            game("civvis-t7-20261127T060000Z", "defeat", 6),          # Religious off: the category's
            game("civvis-t7-20261127T070000Z", "win", 7),             # Religious off, and a win
            game("civvis-t7-20261127T080000Z", "rival_victory", 8),   # Religious on: the benchmark's
            game("civvis-t7-20261127T090000Z", "rival_victory", 9),   # off, said by the first run only
            game("civvis-t7-20261127T090000Z-cont1", "defeat", 9),    # the run it ended in
            game("civvis-t7-20261127T100000Z", "win", 10),            # off, but the Diplomatic on: neither's
            game("civvis-t8-20261126T060000Z", "win", 6),
        ]
        said = {
            "civvis-t7-20261127T060000Z": {"diplomatic": False, "religious": False},
            "civvis-t7-20261127T070000Z": {"diplomatic": False, "religious": False},
            "civvis-t7-20261127T080000Z": {"diplomatic": False, "religious": True},
            "civvis-t7-20261127T090000Z": {"diplomatic": False, "religious": False},
            "civvis-t7-20261127T100000Z": {"diplomatic": True, "religious": False},
        }
        asked = []
        switches = lambda tags: asked.append(tags) or {tag: said[tag] for tag in tags if tag in said}
        series = home_rankings.tournament_series(rows, [bench, later], switches=switches)
        # A category is no tournament: no number, and after every
        # tournament's series though it began last.
        self.assertEqual([(s["id"], s["tournament"], s["category"], s["games"], s["wins"], s["losses"]) for s in series],
                         [(2, "later", None, 1, 1, 0), (1, "bench", None, 2, 1, 1), (None, "third", 0, 3, 1, 2)])
        # One read for every game a definition naming switches holds, and
        # the run a game ended in asked before its first.
        self.assertEqual(len(asked), 1)
        self.assertIn("civvis-t7-20261127T090000Z-cont1", asked[0])
        self.assertNotIn("civvis-t8-20261126T060000Z", asked[0])
        # Every game is in one of the two or in neither, never both.
        played = home_rankings.tournament_series(rows, [bench], detail=True, switches=switches)
        self.assertEqual([(s["definition"], s["category"]) for s in played], [(0, None), (0, 0)])
        keys = [key for s in played for key, _ in s["played"]]
        self.assertEqual(len(keys), len(set(keys)))
        self.assertNotIn("civvis-t7-20261127T100000Z", keys)
        # A switch no summary reports is on: without a reader the benchmark
        # counts every game, as it did, and the category none, and the
        # finite tournaments keep their numbers either way.
        plain = home_rankings.tournament_series(rows, [bench, later])
        self.assertEqual([(s["id"], s["tournament"], s["games"]) for s in plain], [(2, "later", 1), (1, "bench", 6)])
        self.assertTrue(home_rankings.played_with({}, {"religious": True}))
        self.assertFalse(home_rankings.played_with({"religious": None}, {"religious": False}))
        self.assertFalse(home_rankings.played_with({"diplomatic": None, "religious": False},
                                                   {"diplomatic": False, "religious": False}))
        # The committed benchmark and its category name the switches so, the
        # category inside the benchmark's definition: a reader walking the
        # list of definitions (the host's tournament videos) finds no new one.
        specs = json.loads((ROOT / "data" / "tournaments.json").read_text(encoding="utf-8"))["tournaments"]
        (committed,) = [spec for spec in specs if spec.get("benchmark")]
        self.assertEqual([(spec["start"], spec.get("victories")) for spec in [committed, *committed["categories"]]], [
            ("civvis-t7-", {"religious": True}),
            ("civvis-t7-20261127T063345Z", {"diplomatic": False, "religious": False}),
            ("civvis-t9-", research_page.DUEL_VICTORIES),
            # T10 (operator 2026-12-04): the three-civ games on the Duel map, told apart from
            # T9's by their player count.
            ("civvis-t9-20261203T214704Z", research_page.DUEL_VICTORIES),
        ])
        # T11 (operator 2026-12-04, "Level, Victory Type & ELO Benchmarking") is a tournament of
        # its own with a category per victory kind, all under its own tag.
        t11 = [spec for spec in specs if spec.get("start") == "civvis-t11-"]
        self.assertEqual([spec for spec in specs if spec.get("categories")], [committed, *t11])
        # All single-seat tournament definitions plus unlisted benchmark series
        # count in the win-rate tables, matching the ELO Leaderboard's stock
        # Firaxis cohort, without restricting the titles to (T7, T11).
        self.assertEqual(
            research_page.rated_specs(specs),
            [*[spec for spec in specs if not spec.get("by_player")], *research_page.UNLISTED_SERIES],
        )
        self.assertIs(t11[0].get("win_rates"), True)
        self.assertEqual(re.findall(r'id="res-title-rates-\w+">[^<(]+\(([^)]+)\)', TOURNAMENTS), [])
        self.assertEqual([(c.get("prefix"), c["match"], c["victories"]) for c in t11[0]["categories"]], [
            ("civvis-t11-", {"players": 6, "map": "Continents.lua"}, {"diplomatic": True, "religious": True}),
            ("civvis-t11-", {"players": 6, "map": "Continents.lua"}, {"diplomatic": False, "religious": True}),
            ("civvis-t11-", {"players": 6, "map": "Continents.lua"}, {"diplomatic": False, "religious": False}),
            ("civvis-t11-", {"players": 2, "map": "Pangaea.lua"}, research_page.DUEL_VICTORIES),
        ])

    def test_the_tournament_definitions_are_committed_and_read(self):
        specs = json.loads((ROOT / "data" / "tournaments.json").read_text(encoding="utf-8"))["tournaments"]
        self.assertTrue(specs)
        # A category is a definition of its own, inside its definition.
        for spec in [*specs, *(category for spec in specs for category in spec.get("categories") or [])]:
            # A run tag (a hotseat table's carries its tournament's prefix,
            # `civvis-t6-<utc>`), or a tag prefix a whole table owns (`civvis-t6-`).
            tag = r"^civvis-((t\d+-)?\d{8}T\d{6}Z|t\d*-?)$"
            self.assertRegex(spec["start"], tag)
            if "end" in spec:
                self.assertRegex(spec["end"], tag)
                self.assertGreater(spec["end"], spec["start"])
            if spec.get("indefinite"):
                # One series that never fills: a size would contradict it.
                self.assertNotIn("series_size", spec)
            else:
                self.assertGreater(spec["series_size"], 0)
            self.assertTrue(spec["conditions"])
            if "note" in spec:
                self.assertIsInstance(spec["note"], str)
                self.assertTrue(spec["note"])
        # Operator 2026-11-20: Tournament 2 (the 30-game series closed at
        # civvis-20261119T223800Z) was scrapped.
        scrapped = [spec for spec in specs if spec.get("end") == "civvis-20261119T223800Z"]
        self.assertEqual(len(scrapped), 1)
        self.assertTrue(scrapped[0]["note"].startswith("Scrapped"))

    def test_a_sentence_cannot_close_the_slot(self):
        data = {"civs": None, "strategies": {"rows": [{"tilt": "</script><b>x"}]}}
        filled = home_rankings.fill(SLOTTED, data)
        self.assertEqual(filled.count("</script>"), SLOTTED.count("</script>"))
        self.assertEqual(json.loads(home_rankings.SLOT.search(filled)[2]), data)

    def test_an_older_revision_publishes_without_either_ranking(self):
        with tempfile.TemporaryDirectory() as empty:
            data = home_rankings.rankings(pathlib.Path(empty))
            self.assertEqual(data, {"civs": None, "strategies": None, "tournaments": None})
            page = pathlib.Path(empty) / "index.html"
            # A landing page from before the column is left byte for byte.
            page.write_text("<html>no slot</html>", encoding="utf-8")
            self.assertEqual(home_rankings.main(["home_rankings.py", empty, str(page)]), 0)
            self.assertEqual(page.read_text(encoding="utf-8"), "<html>no slot</html>")
            page.write_text(SLOTTED, encoding="utf-8")
            self.assertEqual(home_rankings.main(["home_rankings.py", empty, str(page)]), 0)
            self.assertEqual(json.loads(home_rankings.SLOT.search(page.read_text(encoding="utf-8"))[2]),
                             {"civs": None, "strategies": None})

    def test_only_a_page_with_the_tournaments_card_is_sent_its_rows(self):
        # The table lives on the Tournaments page now. A lane pinned to a home
        # page that still has the card is published by this script too and
        # keeps its table; head's page has no card and is not sent the rows.
        data = {"civs": None, "strategies": None, "tournaments": [{"id": 1}]}
        self.assertEqual(home_rankings.for_page(SLOTTED, data), {"civs": None, "strategies": None})
        older = SLOTTED.replace('id="rank-civs"', 'id="rank-tournaments"></section><section id="rank-civs"', 1)
        self.assertEqual(home_rankings.for_page(older, data), data)
        with tempfile.TemporaryDirectory() as empty:
            page = pathlib.Path(empty) / "index.html"
            page.write_text(older, encoding="utf-8")
            self.assertEqual(home_rankings.main(["home_rankings.py", empty, str(page)]), 0)
            self.assertIn("tournaments", json.loads(home_rankings.SLOT.search(page.read_text(encoding="utf-8"))[2]))

    def test_civ_ranking_deduplicates_resumes_and_excludes_modded_hotseat_and_duel_games(self):
        rows = [
            {"tag": "civvis-20261215T010000Z", "outcome": "unfinished", "difficulty": "DIFFICULTY_DEITY",
             "civ": "CIVILIZATION_ROME", "players": 6, "map": "Continents.lua"},
            {"tag": "civvis-20261215T010000Z-cont1", "outcome": "win", "victory": "VICTORY_TECHNOLOGY",
             "difficulty": "DIFFICULTY_DEITY", "civ": "CIVILIZATION_ROME", "players": 6, "map": "Continents.lua"},
            {"tag": "civvis-20261215T020000Z", "outcome": "win", "victory": "VICTORY_TECHNOLOGY",
             "difficulty": "DIFFICULTY_DEITY", "civ": "CIVILIZATION_GREECE", "players": 6, "map": "Continents.lua"},
            {"tag": "civvis-20261215T030000Z", "outcome": "win", "victory": "VICTORY_CONQUEST",
             "difficulty": "DIFFICULTY_DEITY", "civ": "CIVILIZATION_JAPAN", "players": 2, "map": "Pangaea.lua"},
            {"tag": "civvis-20261215T040000Z", "outcome": "win", "victory": "VICTORY_SCIENCE",
             "difficulty": "DIFFICULTY_DEITY", "civ": "CIVILIZATION_ROME+CIVILIZATION_GREECE", "mode": "hotseat"},
        ]
        ranked = home_rankings.civ_ranking(rows, ["Rome", "Greece", "Japan"], modded_tags=frozenset({"civvis-20261215T020000Z"}))
        self.assertEqual((ranked["games"], ranked["wins"]), (1, 1))
        self.assertEqual([r["name"] for r in ranked["rows"]], ["Rome"])

    def test_home_structured_search_metadata_is_valid_json_ld(self):
        landing = (BETA / "landing.html").read_text(encoding="utf-8")
        block = re.search(r'<script type="application/ld\+json">\s*(\{.*?\})\s*</script>', landing, re.S)
        self.assertIsNotNone(block, "Home page should expose Schema.org JSON-LD metadata")
        data = json.loads(block.group(1))
        self.assertEqual(data.get("@context"), "https://schema.org")
        graph = {node["@type"]: node for node in data.get("@graph", [])}
        self.assertIn("WebSite", graph)
        self.assertIn("SoftwareApplication", graph)
        self.assertEqual(graph["WebSite"]["url"], "https://civvis.ai/home/")
        self.assertEqual(graph["SoftwareApplication"]["offers"]["price"], "0")
        self.assertIn("3859997201", graph["SoftwareApplication"]["downloadUrl"])

    def test_section_header_ctas_render_as_mobile_pills_consistently(self):
        for filename, cls, sep in (
            ("landing.html", ".home-bench-more", ".home-bench-sep"),
            ("elo.html", ".elo-leaderboard-cta", ".elo-cta-sep"),
            ("tournaments.html", ".tour-elo-more", ".tour-elo-sep"),
            ("research.html", ".res-head-cta", ".res-cta-sep"),
        ):
            page = (BETA / filename).read_text(encoding="utf-8")
            with self.subTest(page=filename):
                self.assertIn(f"{cls} a {{ padding: 4px 10px; border: 1px solid var(--border); border-radius: 999px;", page)
                self.assertIn(f"{sep} {{ display: none; }}", page)
                self.assertRegex(page, rf"@media \(pointer: coarse\)[^{{]*\{{(?:[^{{}}]*\{{[^{{}}]*\}})*[^{{}}]*{re.escape(cls)} a")


if __name__ == "__main__":
    unittest.main()
