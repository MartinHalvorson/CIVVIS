#!/usr/bin/env python3
"""What the published pages say in their own source, line for line.

These checks were Rust tests of the simulator's server until 2026-12-23
(`src/server/tests.rs`), which read seven pages of `beta/` and `publish.sh`
as text. None of it is about the server. While they stood there, a pull
request that changed a word on a page had to run the whole Rust suite, four
jobs of eight minutes, to learn whether one of these lines was still there.

The server's tests keep what the simulator and the site share: the shim
(`shim.js`), the router (`_worker.js`) and the viewer's own masthead.
"""

from __future__ import annotations

import pathlib
import re
import unittest

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent


def page(name: str) -> str:
    return (BETA / name).read_text(encoding="utf-8")


class Page(unittest.TestCase):
    maxDiff = None

    def holds(self, text: str, pieces: tuple[str, ...]) -> None:
        for piece in pieces:
            with self.subTest(lost=piece[:80]):
                self.assertTrue(piece in text, f"the page lost {piece!r}")

    def lacks(self, text: str, gone: tuple[str, ...]) -> None:
        for piece in gone:
            with self.subTest(kept=piece):
                self.assertFalse(piece in text, f"the page still says {piece!r}")


class Home(Page):
    """The home page lists the site's pages from its header, itself ringed in
    white, as the viewer's masthead does; below that it is one paragraph, the
    comparison pictures and six videos, two by two (operator, 2026-11-22 and
    2026-11-24; `home_rankings_test.py` pins them)."""

    @classmethod
    def setUpClass(cls):
        cls.landing = page("landing.html")

    def test_it_lists_the_sites_in_the_operators_order_with_itself_ringed(self):
        # One row across the top, over the title (operator, 2026-11-24: "try
        # putting the vertical menu from home... civ across the top instead"),
        # and Other drops its pages down ("charts/ can drop down folder
        # style and the user can pick the right chart"). Every link is
        # relative to the lane's /home, so the test lane's opens the test
        # lane's viewer.
        #
        # The order was asked on 2026-12-25 (operator: "first lets have battle
        # civvis... then civvis, then ai debugger, then home, then other").
        # Battle CIVVIS AI in Civ 6 opens the site's own setup page. Charts/
        # became Other the same day, the three games went to its foot under
        # their own caption, and the link to Civ 6 on Steam came off ("lets
        # change charts/ to Other and lets move thought exercises to the
        # bottom of other. lets remove civ 6 link too").
        self.holds(self.landing, (
            ('<header class="shell site-header">\n'
             "    <!-- The site's pages,"),
            ('<nav class="site-nav" aria-label="CIVVIS sites">\n'
             '      <a class="site-link" href="../battle-civvis-ai-in-civ-6/" title="Get CIVVIS AI fix from the Steam Workshop for '
             'Single Player or set up the desktop app for Hot Seat.">Battle CIVVIS AI in Civ 6 '
             '⚔️</a>\n'
             '      <a class="site-link" href="../" title="Every civilization is played by a CIVVIS AI agent.">CIVVIS</a>\n'
             '      <a class="site-link" href="../debugger" title="You play one civilization. CIVVIS AI agents play the '
             'rest.">AI Debugger</a>\n'
             '      <a class="site-link" href="./" aria-current="page">Home</a>\n'
             '      <div class="site-folder">\n'
             '        <a class="site-link" href="../charts/general/" title="Charts of the games CIVVIS AI agents play, and thought exercises to play yourself.">Other</a>\n'
             '        <div class="site-menu">\n'
             '          <a class="site-link sub-link" href="../charts/general/" '),
            ('track changes over time.">ELO Rankings</a>\n'
             '          <a class="site-link sub-link" href="../charts/tournaments/" title="Series of games that each test a question, in Civilization VI or in the simulator: running, scheduled and finished.">Tournaments</a>\n'
             '          <a class="site-link sub-link" href="../charts/win-analytics/" '),
            ('CIVVIS Performance</a>\n'
             '          <a class="site-link sub-link" href="../charts/project-chronology/" title="The project&#8217;s '
             'milestones along a timeline: AI capability, simulator performance, new features.">Project Chronology</a>\n'
             '          <a class="site-link sub-link" href="../charts/unreviewed-gen-ai-charts/" title="Charts that AI agents made on their own and the developer has not reviewed yet.">Unreviewed Gen AI Charts</a>\n'
             '          <span class="site-group">Thought exercises</span>\n'
             '          <a class="site-link sub-link" href="../edge-of-tomorrow" title="Play one civilization, and jump back to a checkpoint when a timeline goes wrong.">CIVVIS: Edge of Tomorrow</a>\n'
             '          <a class="site-link sub-link" href="../doctor-strange" title="Branch one world into parallel timelines and simulate rival AI strategies side by side.">Doctor Strange\'s CIVVIS</a>\n'
             '          <a class="site-link sub-link" href="../moneyball" title="Draft player strategies from their stats alone, ten turns at a time, to guide a civ to victory.">CIVVIS: Moneyball</a>\n'
             '        </div>\n'
             '      </div>\n'
             '    </nav>\n'),
        ))

    def test_the_row_is_drawn_as_the_operator_asked(self):
        # The names are in capitals, and the page on screen is ringed
        # in white: gold is CIVVIS's (operator, 2026-11-24: "lets give civvis
        # a gold background on the button, rather than black"; again since
        # 2026-11-26, "return civvis to a gold highlight").
        self.holds(self.landing, (
            ('    text-transform: uppercase;\n'
             '  }\n'
             '  .site-link:hover,'),
            '.site-nav { display: flex; flex: 1 0 100%; flex-wrap: wrap; align-items: center; gap: 5px; }',
            ('.site-link[aria-current="page"],\n'
             '  .site-folder:has([aria-current="page"]) > .site-link { box-shadow: inset 0 0 0 2px #fff; }'),
            '.site-link[href$="../"] { background: linear-gradient(145deg, #dec176, #aa7d30); color: #17130c;',
        ))
        # Every name stands on one line (operator, 2026-11-21: "make sure it
        # fits on one line"): the row wraps between names, and no rule
        # narrows a name to its longest word.
        self.lacks(self.landing, ("min-content",))

    def test_the_title_the_projects_links_and_the_videos_are_there(self):
        # The publish check finds the page by the links' label (`verify.py`).
        # The videos have no heading over them (operator, 2026-11-22: "Drop
        # "watch" title or whatever from this section").
        self.holds(self.landing, (
            ('    </script>\n'
             '    <div class="site-brand">\n'
             '      <div class="site-lockup">\n'
             '        <h1 class="site-title">CIVVIS<span>.ai</span></h1>'),
            '<nav class="utility-nav" aria-label="CIVVIS links">',
            'id="report-open"',
            '<section class="watch" id="watch" aria-label="Videos">',
            '.watch-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 22px 16px; }',
            '<ul class="utility-lists" aria-label="Top playlists">',
        ))

    def test_every_page_s_report_button_opens_the_form_that_needs_no_account(self):
        # Until 2026-12-25 every other page's button opened GitHub's form,
        # which asks for a GitHub account: few who play the game have one.
        self.holds(self.landing, (
            'if (location.hash !== "#report" || dialog.open',
            'addEventListener("hashchange", byName);\n    byName();',
            # GitHub's refusal reaches the page as a 502, not a 503.
            'answer.status >= 500',
        ))
        linked = 0
        for path in sorted(BETA.glob("*.html")):
            text = path.read_text(encoding="utf-8")
            address = re.search(r'<link rel="canonical" href="https://civvis\.ai/([^"]*)">', text)
            if "Suggest Feature / Report Issue" not in text or path.name == "landing.html":
                continue
            with self.subTest(page=path.name):
                self.assertIn(f'<a class="utility-link" href="{"../" * address[1].count("/")}home/#report">', text)
                self.assertNotIn("issues/new", text)
                linked += 1
        self.assertEqual(linked, 10)

    def test_every_published_page_carries_social_preview_metadata(self):
        checked = 0
        for path in sorted(BETA.glob("*.html")):
            if path.name in ("404.html", "chess.html"):
                continue
            text = path.read_text(encoding="utf-8")
            with self.subTest(page=path.name):
                for tag in (
                    '<meta property="og:site_name" content="CIVVIS.ai">',
                    '<meta property="og:type" content="website">',
                    '<meta property="og:title" content="',
                    '<meta property="og:description" content="',
                    '<meta property="og:image" content="https://civvis.ai/home/assets/',
                    '<meta name="twitter:card" content="summary_large_image">',
                ):
                    self.assertIn(tag, text)
                checked += 1
        self.assertEqual(checked, 12)

    def test_what_left_the_page_stays_away(self):
        # The speed timeline went to CIVVIS Performance on 2026-11-24, the
        # benchmark to Tournaments on 2026-12-13, with their slots.
        self.lacks(self.landing, (
            'id="speed"',
            'id="home-speedup"',
            'id="bench"',
            'id="home-benchmark"',
        ))
        # Names the list has had. Wizard Chess was set aside on 2026-11-24
        # (operator: "lets set aside wizard chess right now. please remove
        # from civvis.ai").
        self.lacks(self.landing, (
            'Strat Debugger',
            'Strategy Debugger',
            '>Research</a>',
            '>Musings</a>',
            '>Auto-Tourneys</a>',
            '>Experiments</a>',
            '../experiments/',
            '>Performance</a>',
            '>Charts</a>',
            'rankings-data',
            'Wizard Chess',
            'wizard-chess',
        ))
        # The game menu: the cards, their verbs and tags, the world picker
        # with its lenses and catalogs, and the column the rankings stood in.
        self.lacks(self.landing, (
            'class="quadrants"',
            'class="mode-card"',
            'card-thumb',
            'card-btn',
            'card-tags',
            'Watch CIVVIS',
            '>Play CIVVIS<',
            'Customize',
            'id="game-picker"',
            'data-pick=',
            'data-lens=',
            'picker-',
            '?setup=1',
            'has-rankings',
        ))
        # The Tactics row, with the battle catalog and the tool that kept it
        # in step with the simulator's.
        self.lacks(self.landing, (
            'id="battle-catalog"',
            'id="battle-picker"',
            'id="row-tactics"',
            'class="row-nav"',
            'class="row-label"',
            'map=battlefield',
            'Tactics',
        ))
        self.assertFalse((ROOT / "tools" / "landing_battles.py").exists(),
                         "it regenerates a block the home page no longer carries")

    def test_its_pictures_are_the_videos_and_the_two_of_the_game(self):
        for asset in ("firaxis-civ6.webp", "civvis-sim.webp"):
            self.assertTrue((BETA / "assets" / asset).is_file(), asset)
            self.assertEqual(self.landing.count(f'<img src="assets/{asset}"'), 1, asset)
        videos = self.landing.count('<img alt="" width="1280" height="720" decoding="async" referrerpolicy="no-referrer" src="https://i.ytimg.com/vi_webp/')
        self.assertEqual(self.landing.count("<img"), videos + 2, "the home page shows an unexpected picture")


class Charts(Page):
    """The pages of charts, under Other, each with the list of them all."""

    @classmethod
    def setUpClass(cls):
        cls.performance, cls.interpretability, cls.publish = page("performance.html"), page("interpretability.html"), page("publish.sh")

    def test_the_list_is_in_the_operators_order(self):
        # Operator, 2026-12-20: "lets move tournaments under charts/. please
        # reorder: general, elo rankings, tournaments, win analytics, civ
        # analytics, civvis ai interpretability, civvis performance, project
        # chronology, less refined gen ai charts". Other, as Charts/ is named
        # since 2026-12-25, opens General.
        self.holds(self.performance, (
            ('      <div class="site-folder">\n'
             '        <a class="site-link" href="../general/" title="Charts of the games CIVVIS AI agents play, and thought exercises to play yourself.">Other</a>\n'
             '        <div class="site-menu">\n'
             '          <a class="site-link sub-link" href="../general/" title="How many games are played, over time: CIVVIS '
             'self-play, Firaxis Single Player Benchmarking, Firaxis Hotseat Testing and Dev Playtesting.">General</a>\n'
             '          <a class="site-link sub-link" href="../elo-rankings/" title="Compare AI ratings by game setup and track changes over time.">ELO Rankings</a>\n'
             '          <a class="site-link sub-link" href="../tournaments/" title="Series of games that each test a question, in Civilization VI or in the simulator: running, scheduled and finished.">Tournaments</a>\n'
             '          <a class="site-link sub-link" href="../win-analytics/" title="Who wins, how and when: the games '
             'against Civilization VI&#8217;s own AI beside the CIVVIS self-play games.">Win Analytics</a>\n'
             '          <a class="site-link sub-link" href="../civ-analytics/" title="How CIVVIS does as each civ, and the '
             'early build orders that win against Deity.">Civ Analytics</a>\n'
             '          <a class="site-link sub-link" href="../civ-ai-interpretability/" title="How a CIVVIS AI agent '
             'decides: one turn step by step, its plan through a game, and what each rule is worth in wins.">Civ AI '
             'Interpretability</a>\n'
             '          <a class="site-link sub-link" href="./" aria-current="page">CIVVIS Performance</a>\n'
             '          <a class="site-link sub-link" href="../project-chronology/" title="The project&#8217;s milestones '
             'along a timeline: AI capability, simulator performance, new features.">Project Chronology</a>\n'
             '          <a class="site-link sub-link" href="../unreviewed-gen-ai-charts/" title="Charts that AI agents made on their own and the developer has not reviewed yet.">Unreviewed Gen AI Charts</a>\n'
             '          <span class="site-group">Thought exercises</span>\n'),
        ))
        self.holds(page("research.html"), (
            ('          <a class="site-link sub-link" href="./" aria-current="page">Win Analytics</a>\n'
             '          <a class="site-link sub-link" href="../civ-analytics/" '),
        ))
        for name in ("elo.html", "civs.html"):
            self.holds(page(name), (
                ('">Civ Analytics</a>\n'
                 '          <a class="site-link sub-link" href="../civ-ai-interpretability/" '),
            ))
        # Civ AI Interpretability took its name on 2026-11-24 (operator:
        # "please change AI interpretability to "Civ AI Interpretability"").
        for text in (self.performance, page("research.html")):
            self.holds(text, (
                ('Deity.">Civ Analytics</a>\n'
                 '          <a class="site-link sub-link" href="../civ-ai-interpretability/" title="How a CIVVIS AI agent '
                 'decides: one turn step by step, its plan through a game, and what each rule is worth in wins.">Civ AI '
                 'Interpretability</a>\n'),
            ))
        self.holds(self.interpretability, (
            ('        <a class="site-link" href="../general/" title="Charts of the games CIVVIS AI agents play, and thought exercises to play yourself.">Other</a>\n'
             '        <div class="site-menu">\n'
             '          <a class="site-link sub-link" href="../general/" '),
        ))

    def test_a_page_states_its_address_and_has_the_slot_its_builder_fills(self):
        self.holds(self.performance, (
            '<script type="application/json" id="performance-data">null</script>',
            '/blob/main/docs/SIMULATOR_PERFORMANCE.md"',
            '<link rel="canonical" href="https://civvis.ai/charts/civvis-performance/">',
        ))
        self.assertTrue((ROOT / "docs" / "SIMULATOR_PERFORMANCE.md").is_file())
        self.holds(self.interpretability, (
            '<script type="application/json" id="interpretability-data">null</script>',
            '<link rel="canonical" href="https://civvis.ai/charts/civ-ai-interpretability/">',
        ))

    def test_ai_insights_is_one_chart_of_the_unreviewed_page(self):
        # Since 2026-12-04, without its title and notes, which only the
        # page's comments name.
        self.assertFalse((BETA / "insights.html").exists())
        unreviewed = page("random.html")
        self.holds(unreviewed, (
            '<script type="application/json" id="insights-data">null</script>',
            '<p class="rnd-from" id="rnd-insights-from">From AI Insights</p>',
        ))
        self.lacks(unreviewed, (
            'class="ins-title"',
            'class="ins-kicker"',
            'class="ins-note"',
        ))

    def test_the_publish_puts_each_page_at_the_address_it_states(self):
        # So a lane pinned to a revision from before the addresses moved keeps
        # the layout its links were written for, AI Insights included. And a
        # root link of the viewer's to a page the lane carries becomes the
        # lane's own; one it does not know is refused.
        self.holds(self.publish, (
            'performance_at="$(address "$performance_page" performance)"',
            'cp "$performance_page" "$out/$performance_at/index.html"',
            'cp "$insights_page" "$out/$insights_at/index.html"',
            'cp "$interpretability_page" "$out/$interpretability_at/index.html"',
            ('for address in dict.fromkeys([*carried, *former]):\n'
             '    needle, replacement = f\'href="/{address}"\', f\'href="{address}/"\'\n'),
        ))


if __name__ == "__main__":
    unittest.main()
