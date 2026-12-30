#!/usr/bin/env python3
"""AI Insights' chart: the games against Civilization VI's own AI, switched
between Lv 5 King and Lv 8 Deity, by the turn they ended.

It was the first insight of AI Insights, the first page under Charts/, from
2026-11-24. On 2026-12-04 it moved to Unreviewed Gen AI Charts without its
title and notes (operator: "move ai inishgt chart into unreviewed gen ai
charts. scra the title and notes"), and AI Insights, with nothing left on it,
left the tree. `insights_page.py` fills its `insights-data` slot there.

    python3 beta/insights_page_test.py
"""

from __future__ import annotations

import contextlib
import io
import json
import pathlib
import re
import subprocess
import tempfile
import unittest

import home_rankings
import insights_page
import research_page
import verify

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
#: Where the chart is now, and the chart: its group on that page.
PAGE = (BETA / "random.html").read_text(encoding="utf-8")
CHART = PAGE[PAGE.index('<section class="rnd-group rnd-insights"'):]
CHART = CHART[:CHART.index('<section class="rnd-group', 1)]
SCRIPT = PAGE[PAGE.index("  // From AI Insights: the levels and the chart"):]
SCRIPT = SCRIPT[:SCRIPT.index("</script>")]
RESEARCH = (BETA / "research.html").read_text(encoding="utf-8")
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")
VIEWER = (ROOT / "web" / "index.html").read_text(encoding="utf-8")

DIFFICULTY = {5: "DIFFICULTY_KING", 6: "DIFFICULTY_EMPEROR", 7: "DIFFICULTY_IMMORTAL", 8: "DIFFICULTY_DEITY"}


def run(tag: str, outcome: str, turns: int, victory: str | None = None, **more) -> dict:
    """One line of the results file, as `civ6_ladder.result_row` writes it."""
    return {
        "tag": tag,
        "game": re.sub(r"-cont\d+$", "", tag),
        "utc": "2026-11-21T10:00:00Z",
        "civ": "CIVILIZATION_ROME",
        "difficulty": "DIFFICULTY_DEITY",
        "players": 6,
        "map": "Continents.lua",
        "outcome": outcome,
        "victory": victory,
        "turns": turns,
        **more,
    }


def ledger(scratch: str, rows: list[dict], short: tuple = ()) -> pathlib.Path:
    """A clone whose ledger holds these result lines, every run played at
    Online speed to 250 turns but the ones tagged in `short`, played to 170."""
    repo = pathlib.Path(scratch)
    repo.mkdir(parents=True, exist_ok=True)
    git = lambda *args: subprocess.run(["git", "-C", scratch, *args], check=True, capture_output=True, text=True)
    git("init", "-q")
    (repo / "results.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
    for row in rows:
        (repo / "runs" / row["tag"]).mkdir(parents=True)
        summary = {"speed": "GAMESPEED_ONLINE", "max_turns": 170 if row["tag"] in short else 250}
        (repo / "runs" / row["tag"] / "summary.json").write_text(json.dumps(summary), encoding="utf-8")
    git("add", "-A")
    git("-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "ledger")
    git("update-ref", "refs/remotes/origin/ledger", "HEAD")
    return repo


#: A small ledger where the stronger the AI, the sooner the games end.
ROWS = [
    # Lv 8 Deity: four games, one of them CIVVIS's.
    run("civvis-20261120T100000Z", "rival_victory", 180, "VICTORY_TECHNOLOGY"),
    run("civvis-20261120T110000Z", "rival_victory", 184, "VICTORY_TECHNOLOGY"),
    run("civvis-20261121T100000Z", "win", 171, "VICTORY_RELIGIOUS"),
    run("civvis-20261122T100000Z", "rival_victory", 190, "VICTORY_CULTURE"),
    # No victory, so no turn: left out, as on Win Analytics.
    run("civvis-20261122T110000Z", "defeat", 120),
    # Played to a 170-turn limit: left out.
    run("civvis-20261122T120000Z", "rival_victory", 170, "VICTORY_SCORE"),
    # Lv 7 Immortal: two games.
    run("civvis-20261119T100000Z", "rival_victory", 196, "VICTORY_TECHNOLOGY", difficulty=DIFFICULTY[7]),
    run("civvis-20261119T110000Z", "rival_victory", 199, "VICTORY_TECHNOLOGY", difficulty=DIFFICULTY[7]),
    # Lv 6 Emperor: nobody has played it.
    # Lv 5 King: three games, two of them CIVVIS's.
    run("civvis-20261101T100000Z", "win", 207, "VICTORY_TECHNOLOGY", difficulty=DIFFICULTY[5]),
    run("civvis-20261102T100000Z", "win", 230, "VICTORY_TECHNOLOGY", difficulty=DIFFICULTY[5]),
    run("civvis-20261103T100000Z", "rival_victory", 250, "VICTORY_SCORE", difficulty=DIFFICULTY[5]),
    # Lv 4 Prince: counted on Win Analytics, and no part of this insight.
    run("civvis-20261104T100000Z", "win", 150, "VICTORY_CULTURE", difficulty="DIFFICULTY_PRINCE"),
]
SHORT = ("civvis-20261122T120000Z",)


class TheRecord(unittest.TestCase):
    def test_the_levels_are_the_four_he_named_in_his_order(self):
        # Operator 2026-11-24: "switching between lv 8, 7, 6, 5", and on
        # 2026-11-25: "in smart ai picks up speed, list 5 6 7 8. default to
        # 5 at the top".
        self.assertEqual(insights_page.LEVELS, [5, 6, 7, 8])
        for level in insights_page.LEVELS:
            self.assertIn(level, research_page.LEVELS)

    def test_a_level_is_its_every_counted_game_and_the_turn_half_were_over_by(self):
        with tempfile.TemporaryDirectory() as scratch:
            data = insights_page.record(ledger(scratch, ROWS, SHORT))
        self.assertEqual(data["turns"], 250)
        self.assertEqual(data["victories"], research_page.VICTORIES)
        levels = data["speed"]["levels"]
        # Weakest first, as he listed them, and a level nobody has played
        # is not there.
        self.assertEqual([(level["level"], level["rung"]) for level in levels], [(5, "King"), (7, "Immortal"), (8, "Deity")])
        king, immortal, deity = levels
        self.assertEqual((deity["games"], deity["won"], deity["from"], deity["to"]), (4, 1, "2026-11-20", "2026-11-22"))
        # Of 171, 180, 184 and 190, half were over by 180 (the lower middle).
        self.assertEqual(deity["median"], 180)
        # A victory type nobody won at the level is left out; one somebody
        # won holds its count on each of the game's 250 turns.
        self.assertEqual(sorted(deity["victories"]), ["culture", "religious", "science"])
        self.assertEqual(len(deity["victories"]["science"]), 250)
        self.assertEqual({turn + 1: n for turn, n in enumerate(deity["victories"]["science"]) if n}, {180: 1, 184: 1})
        self.assertEqual(sum(map(sum, deity["victories"].values())), deity["games"])
        self.assertEqual((immortal["games"], immortal["won"], immortal["median"]), (2, 0, 196))
        self.assertEqual((king["games"], king["won"], king["median"]), (3, 2, 230))
        self.assertEqual(sorted(king["victories"]), ["science", "score"])

    def test_the_games_are_win_analytics_own(self):
        # The chart is Win Analytics' "CIVVIS vs Lv 8 Deity AI" (operator:
        # "we should show the civvis vs lv 8 deity ai chart"), so a level's
        # games here are that page's every game of the level, turn for turn.
        with tempfile.TemporaryDirectory() as scratch:
            source = ledger(scratch, ROWS, SHORT)
            said = io.StringIO()
            with contextlib.redirect_stderr(said):
                there = research_page.research(source)
            here = insights_page.record(source)
        for level in here["speed"]["levels"]:
            games = there["levels"][str(level["level"])]["windows"]["all"]
            self.assertEqual(level["games"], games["games"])
            self.assertEqual((level["from"], level["to"]), (games["from"], games["to"]))
            for victory, turns in level["victories"].items():
                self.assertEqual(turns, games["victories"][victory]["turns"])
        source = (BETA / "insights_page.py").read_text(encoding="utf-8")
        self.assertIn("research_page.level_groups(rows, lambda tags: research_page.unmodded_limits(source, tags))", source)
        self.assertIn("research_page.window(played.get(level) or [], None)", source)

    def test_no_ledger_is_no_record_and_never_an_error(self):
        with tempfile.TemporaryDirectory() as scratch:
            self.assertIsNone(insights_page.record(pathlib.Path(scratch)))
        with tempfile.TemporaryDirectory() as scratch:
            # A ledger with games, and none at the four levels.
            rows = [run("civvis-20261104T100000Z", "win", 150, "VICTORY_CULTURE", difficulty="DIFFICULTY_PRINCE")]
            self.assertIsNone(insights_page.record(ledger(scratch, rows)))

    def test_nothing_warns_of_the_turn_now_that_no_title_claims_it(self):
        # Until 2026-12-04 a publish warned when a stronger level's games
        # were no sooner over, since the title said they would be. The title
        # is gone, so the chart draws what the games say and nothing warns.
        self.assertFalse(hasattr(insights_page, "not_falling"))
        rows = [
            run("civvis-20261120T100000Z", "rival_victory", 210, "VICTORY_TECHNOLOGY"),
            run("civvis-20261119T100000Z", "rival_victory", 196, "VICTORY_TECHNOLOGY", difficulty=DIFFICULTY[7]),
        ]
        with tempfile.TemporaryDirectory() as scratch:
            page = pathlib.Path(scratch) / "index.html"
            page.write_text(PAGE, encoding="utf-8")
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                self.assertEqual(insights_page.main(["insights_page.py", str(ledger(scratch + "/l", rows)), str(page)]), 0)
        self.assertEqual(out.getvalue(), "")
        self.assertNotIn("::warning::", err.getvalue())

    def test_the_record_is_written_into_the_pages_slot(self):
        with tempfile.TemporaryDirectory() as scratch:
            source = ledger(scratch + "/l", ROWS, SHORT)
            page = pathlib.Path(scratch) / "index.html"
            page.write_text(PAGE, encoding="utf-8")
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                self.assertEqual(insights_page.main(["insights_page.py", str(source), str(page)]), 0)
            written = json.loads(insights_page.SLOT.search(page.read_text(encoding="utf-8"))[2])
            self.assertEqual(written, insights_page.record(source))
            # Nothing but the slot moved.
            self.assertEqual(insights_page.SLOT.sub(r"\1null\3", page.read_text(encoding="utf-8")), PAGE)
        self.assertEqual(out.getvalue(), "")
        self.assertIn("insights_page: wrote the games against the AI (Lv 5 3, Lv 7 2, Lv 8 4) into ", err.getvalue())
        # A name or a sentence cannot close the script element.
        self.assertIn("\\u003c", insights_page.fill(PAGE, {"speed": "</script>"}))
        self.assertIsNone(insights_page.fill("<p>no slot</p>", {}))
        self.assertEqual(PAGE.count('<script type="application/json" id="insights-data">null</script>'), 1)


class TheChart(unittest.TestCase):
    def test_it_came_without_its_title_and_notes(self):
        # Operator 2026-12-04: "move ai inishgt chart into unreviewed gen ai
        # charts. scra the title and notes". Gone: "Insight 1" and "Smarter AI
        # accelerates faster through the game" over it (2026-11-24, renamed
        # 2026-11-26), and his Note 1 and Note 2 under it (2026-11-24).
        for gone in ("Insight 1", "Smarter AI accelerates", "picks up speed", "ins-kicker", "ins-title",
                     "ins-notes", "ins-note", "Note 1", "Note 2", "Strong AI could block",
                     "removing the human from"):
            self.assertNotIn(gone, re.sub(r"<!--.*?-->", "", CHART, flags=re.S), gone)
        style = PAGE[PAGE.index("<style>"):PAGE.index("</style>")]
        for gone in (".ins-kicker", ".ins-title", ".ins-notes", ".ins-note"):
            self.assertNotIn(gone, style)
        # The rest is the chart: the levels it switches between over it, and
        # what it counts closed under it, in one card.
        self.assertEqual(CHART.count('<div class="ins-insight" id="ins-speed"'), 1)
        for part in ('id="ins-speed-levels"', 'id="ins-speed-chart-title"', 'id="ins-speed-plot"', '<details class="fine">'):
            self.assertIn(part, CHART)
        self.assertLess(CHART.index('id="ins-speed-levels"'), CHART.index('id="ins-speed-plot"'))
        self.assertLess(CHART.index('id="ins-speed-plot"'), CHART.index('<details class="fine">'))
        # It came from AI Insights, which is no page now.
        self.assertIn('<h2 class="rnd-from" id="rnd-insights-from">From AI Insights</h2>', CHART)
        self.assertFalse((BETA / "insights.html").exists())

    def test_the_switch_lists_lv_5_6_7_8_and_opens_on_lv_5(self):
        # "we should show the civvis vs lv 8 deity ai chart, switching
        # between lv 8, 7, 6, 5", and the next day "in smart ai picks up
        # speed, list 5 6 7 8. default to 5 at the top": four rows, Lv 5 at
        # the top and Lv 8 at the foot, each a button, with Lv 5's pressed
        # as the page opens and the chart named for it.
        switch = CHART[CHART.index('<div class="ins-levels" id="ins-speed-levels"'):]
        switch = switch[:switch.index("</div>")]
        rows = re.findall(r'<button type="button" data-level="(\d)" data-rung="([A-Za-z]+)" aria-pressed="(true|false)" title="[^"]+">'
                          r'<span class="ins-level-name"><b>Lv (\d)</b>([A-Za-z]+)</span>', switch)
        self.assertEqual([int(level) for level, *_ in rows], [5, 6, 7, 8])
        self.assertEqual([int(level) for level, *_ in rows], insights_page.LEVELS)
        self.assertEqual(len(rows), switch.count("<button"))
        for level, rung, pressed, shown, name in rows:
            # A row names its level as the site does everywhere.
            self.assertEqual(rung, home_rankings.CIV6_RUNGS[int(level) - 1].title())
            self.assertEqual((shown, name), (level, rung))
            self.assertEqual(pressed, "true" if level == "5" else "false")
            self.assertEqual(research_page.level_name(int(level)), f"Lv {level} {rung}")
        # Every row has a bar, the turn it stands for and the games counted.
        for part in ("data-bar", "data-turn", "data-games"):
            self.assertEqual(switch.count(part), len(rows))
        # The chart is named as Win Analytics names it, for the level chosen.
        self.assertIn('<h3 class="ins-chart-title" id="ins-speed-chart-title" data-say="CIVVIS vs {level} AI">CIVVIS vs Lv 5 King AI</h3>', PAGE)
        self.assertIn('data-say="CIVVIS vs {level} {ais}">CIVVIS vs Lv 8 Deity AI</h2>', RESEARCH)
        # And by the name he gave that chart there the same day: "lets call
        # it: Turn Length and Victory Type Histogram of All Games".
        self.assertIn('<p class="ins-chart-kind">Turn Length and Victory Type Histogram of All Games</p>', PAGE)
        self.assertIn("<span data-title>Turn Length and Victory Type Histogram of All Games</span>", RESEARCH)
        # The level drawn first is the first row's, whichever that is.
        self.assertIn("const state = { level: played[0], playing: 0 };", PAGE)

    def test_a_bar_is_the_turn_from_zero_and_the_chart_is_the_whole_game(self):
        # A row's bar is as long as its turn out of the game's 250, from
        # zero: the stronger the AI, the shorter the bar, by no trick of the
        # scale. The chart under it runs the whole game too, as Win
        # Analytics' does, and its four levels share one scale of shares.
        self.assertIn('row.querySelector("[data-bar]").style.width = "calc((100% - 76px) * " + (level.median / TURNS).toFixed(4) + ")";', PAGE)
        self.assertIn("const x = (turn) => m.l + (turn / TURNS) * (width - m.l - m.r);", PAGE)
        self.assertIn("const YMAX = Math.max(...played.flatMap((level) => Array.from({ length: SPANS }, (_, i) => total(level, i) / LEVELS[level].games)));", PAGE)
        # The turn marked on the chart is the record's, the one on the row.
        self.assertIn("median: LEVELS[level].median,", PAGE)
        self.assertIn('label.textContent = "Half over by turn " + Math.round(shown.median);', PAGE)
        self.assertIn('row.querySelector("[data-turn]").textContent = "Turn " + level.median;', PAGE)

    def test_the_plot_never_stays_on_one_level_under_anothers_name(self):
        # The plot moves between levels over half a second of frames. A
        # browser that draws none (a tab in the background) is not waited
        # for, and a reader who asked for less motion is given none.
        self.assertIn("settle = setTimeout(() => { cancelAnimationFrame(frame); shown = to; paint(); }, LASTS + 80);", PAGE)
        self.assertIn("if (still.matches) { shown = to; paint(); return; }", PAGE)
        self.assertIn('const still = matchMedia("(prefers-reduced-motion: reduce)");', PAGE)
        self.assertIn("  @media (prefers-reduced-motion: reduce) { .rnd-insights .ins-level-bar { transition: none; } }\n", PAGE)

    def test_play_runs_the_levels_weakest_first_and_stops(self):
        # The button plays Lv 5 to Lv 8, so the endings are seen to come
        # sooner as the AI gets stronger; it is not shown with one level.
        self.assertIn('<button type="button" class="ins-play" id="ins-speed-play" aria-pressed="false" title="Animate the game-length histogram from Lv 5 King through Lv 8 Deity" hidden>Play Lv 5 to Lv 8</button>', PAGE)
        self.assertIn("const climb = played.slice().sort((a, b) => Number(a) - Number(b));", PAGE)
        self.assertIn("if (climb.length > 1) {", PAGE)
        self.assertIn("if (state.playing) stop();", PAGE)

    def test_what_the_chart_counts_is_closed_and_says_what_a_level_is(self):
        note = CHART[CHART.index('<details class="fine">'):]
        note = note[:note.index("</details>")]
        self.assertIn("<summary>How it is counted</summary>", note)
        # A level of Civilization VI's AI is a stronger player, by bonuses:
        # the note says what "smarter" stands on here.
        self.assertIn("A higher level is a stronger AI: Civilization VI gives its AI bigger bonuses at each level, not a different way of deciding.", note)
        self.assertIn("the turn marked is the median: half the level&#8217;s games were over by it.", note)
        self.assertIn('<a href="../win-analytics/">The same games on Win Analytics</a>', note)
        self.assertNotIn("<details class=\"fine\" open", CHART)

    def test_with_no_record_the_chart_stays_folded_away(self):
        # Its group is shown when its record arrives, as each group of the
        # page is (`random_page_test`), and its script draws nothing without.
        self.assertIn('<section class="rnd-group rnd-insights" id="rnd-insights" data-slot="insights-data" aria-labelledby="rnd-insights-from" hidden>', CHART)
        self.assertIn("if (!speed || !Array.isArray(speed.levels) || !speed.levels.length) return;", SCRIPT)
        for gone in ("ins-empty", "ins-record"):
            self.assertNotIn(gone, PAGE)
        # Names and figures reach the page as text, never as markup.
        self.assertNotIn("innerHTML", SCRIPT)


class ThePublish(unittest.TestCase):
    def test_main_publishes_the_chart_on_unreviewed_gen_ai_charts(self):
        loop = re.search(r'for filler in ([a-z_. ]+); do\n    fill "\$filler" "\$out/\$random_at/index.html"', PUBLISH)
        self.assertEqual(loop[1].split()[0], "insights_page.py")
        self.assertEqual(PAGE.count('<script type="application/json" id="insights-data">null</script>'), 1)

    def test_ai_insights_is_in_no_site_list_and_charts_opens_its_first_page(self):
        # Charts/ opens its first page, in the viewer as on every page
        # (`site_list_row_test`): Civ AI Interpretability once AI Insights
        # left, Civ Analytics from 2026-12-10, when Civ AI
        # Interpretability went under ELO Rankings, and General since
        # 2026-12-20, when it was put first.
        # The folder is named Other since 2026-12-25.
        self.assertRegex(VIEWER, r'id="otherlink" href="/charts/general" target="_top"[^>]*>Other</a>')
        for page in sorted(BETA.glob("*.html")):
            with self.subTest(page=page.name):
                text = page.read_text(encoding="utf-8")
                self.assertNotIn(">AI Insights</a>", text)
                self.assertNotIn('href="../ai-insights/"', text)
                self.assertNotIn('href="../charts/ai-insights/"', text)
        self.assertNotIn("ai-insights", VIEWER)

    def test_a_revision_from_before_keeps_its_ai_insights_page(self):
        # A lane is one revision's site: one pinned to a revision from before
        # 2026-12-04 has the page and links it, Charts/ first, so the publish
        # still places it there, filled as it was, and main's lane, without
        # it, is published without it.
        for line in (
            'insights_page="$source_tree/beta/insights.html"',
            'if [ -f "$insights_page" ]; then',
            'insights_at="$(address "$insights_page" charts/ai-insights)"',
            'mkdir -p "$out/$insights_at"',
            'cp "$insights_page" "$out/$insights_at/index.html"',
            'fill insights_page.py "$out/$insights_at/index.html"',
            'pages+=("$insights_at")',
            "without+=(ai-insights)",
        ):
            self.assertIn(line, PUBLISH)
        self.assertNotIn('"$repo_root/beta/insights', PUBLISH)
        # Before every other page of Charts/ such a lane has, so `/charts`
        # opens it there as it did: General, the first page of Charts/ since
        # 2026-12-20 and so the first of them in the list, was written a week
        # after AI Insights left, and Tournaments was at tournaments then.
        added = re.findall(r'pages\+=\("\$([a-z]+)_at"\)', PUBLISH)
        self.assertEqual(added[:4], ["home", "general", "tournaments", "insights"])
        # The publish check knows it by its slot where a lane has it, and does
        # not ask the test lane, main's, for it.
        self.assertEqual(verify.PAGES["charts/ai-insights"], b'id="insights-data"')
        self.assertIn("charts/ai-insights", verify.RETIRED)


if __name__ == "__main__":
    unittest.main()
