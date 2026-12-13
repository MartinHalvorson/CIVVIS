#!/usr/bin/env python3
"""Battle CIVVIS AI in Civ 6: the setup steps, on the site, for every system.

Operator, 2026-12-03: "in civvis battle against civvis ai in civ 6 or
whatever, the online page should have instruction on how to help setup
visually. at top, Windows, Mac, Linux. each has 3 instructions - whatever
steam game to buy in col 1, civvis download, mod in steam in col 3. this will
be our canonical setup instructions. github readme should reference the
website version for setup."

Operator, 2026-12-05: Mac and Windows only (no Linux), the bare minimum
steps in the most efficient order. The download adds the mod itself, so it is
no step of its own.

So `beta/battle.html`, at `battle-civvis-ai-in-civ-6/`, opens on a row of
two tabs, Windows and Mac, and under each a panel of three numbered columns:
the game on Steam, the CIVVIS download, Play. Every page's site list and the
simulator open it, and the README points to it rather than repeating the
steps.

    python3 beta/battle_page_test.py
"""

from __future__ import annotations

import ast
import html
import pathlib
import re
import unittest

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
PAGE = (BETA / "battle.html").read_text(encoding="utf-8")
README = (ROOT / "README.md").read_text(encoding="utf-8")
VIEWER = (ROOT / "web" / "index.html").read_text(encoding="utf-8")
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")
# A page `publish.sh` still publishes from a pinned revision that has it,
# which main's tree no longer does (AI Insights since 2026-12-04), is not here.
SOURCES = sorted(source for source in set(re.findall(r'_page="\$source_tree/beta/([a-z_]+\.html)"', PUBLISH))
                 if (BETA / source).is_file())

ADDRESS = "battle-civvis-ai-in-civ-6"
URL = f"https://civvis.ai/{ADDRESS}/"
RELEASE = "https://civvis.ai/github/releases/download/hotseat/"
STEAM_CIV6 = "https://store.steampowered.com/app/289070/Sid_Meiers_Civilization_VI/"
STEAM_STORM = "https://store.steampowered.com/app/947510/Sid_Meiers_Civilization_VI_Gathering_Storm/"
SYSTEMS = [("windows", "Windows"), ("mac", "Mac")]


def window_words() -> dict:
    """The CIVVIS window's own words (`tools/civvis_play_app.py`), read from its
    source: the page quotes them, so a player finds on the window what the
    page told them to look for."""
    tree = ast.parse((ROOT / "tools" / "civvis_play_app.py").read_text(encoding="utf-8"))
    wanted = {"SETUPS", "OPPONENTS", "QUICK_NOTE", "BEHIND_NOTICE"}
    words = {}
    for node in tree.body:
        if isinstance(node, ast.Assign) and len(node.targets) == 1:
            name = getattr(node.targets[0], "id", None)
            if name in wanted:
                words[name] = ast.literal_eval(node.value)
    return words


def said(fragment: str) -> str:
    """A piece of the page as a reader sees it: no tags, entities resolved."""
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]+>", "", fragment))).replace("\u2019", "'")


def panel(os: str) -> str:
    start = PAGE.index(f'<section class="bt-panel" role="tabpanel" id="bt-{os}"')
    return PAGE[start:PAGE.index("</section>", start)]


def steps(os: str) -> list[str]:
    return re.findall(r'<li class="bt-step [^"]+">(.*?)\n        </li>', panel(os), re.S)


class SetupPage(unittest.TestCase):
    def test_it_is_published_at_its_name_in_the_site_list(self):
        self.assertIn("battle.html", SOURCES)
        self.assertIn(f'<link rel="canonical" href="{URL}">', PAGE)
        self.assertIn(f'battle_at="$(address "$battle_page" {ADDRESS})"', PUBLISH)

    def test_windows_and_mac_are_tabs_at_the_top(self):
        main = PAGE[PAGE.index('<main class="shell" id="bt-setup">'):]
        tabs = main[main.index('<div class="bt-os" role="tablist"'):]
        tabs = tabs[:tabs.index("</div>")]
        found = re.findall(r'<button type="button" role="tab" id="bt-tab-([a-z]+)" aria-controls="bt-\1"[^>]*>\s*<svg.*?</svg>\s*([A-Za-z]+)\s*</button>', tabs, re.S)
        self.assertEqual(found, SYSTEMS)
        # Over every panel: the tabs come before the first step.
        self.assertLess(main.index('role="tablist"'), main.index('class="bt-steps"'))
        # One panel shown as it is written (Windows, first), the others
        # until the script picks the visitor's own.
        self.assertNotIn("hidden", re.search(r'<section class="bt-panel"[^>]*id="bt-windows"[^>]*>', PAGE).group(0))
        for os in ("mac",):
            self.assertRegex(PAGE, rf'<section class="bt-panel" role="tabpanel" id="bt-{os}" aria-labelledby="bt-tab-{os}" hidden>')
        # Without a script every panel shows.
        self.assertIn("<noscript><style>.bt-panel[hidden] { display: block; }", PAGE)

    def test_there_is_no_linux_panel(self):
        self.assertNotIn('id="bt-linux"', PAGE)
        self.assertNotIn('data-os="linux"', PAGE)
        # What Linux can do (2026-12-05): CIVVIS runs there and Civ 6 has a
        # Linux version, but the download that plays inside Civ 6 does not.
        self.assertIn("Linux: CIVVIS itself runs there (civvis.ai in a browser, or the engine built from source), and Civ 6 has a Linux version on Steam, but the CIVVIS download that plays inside Civ 6 is Mac and Windows only for now.", said(PAGE))

    def test_each_system_has_three_steps_steam_civvis_and_play(self):
        for os, _ in SYSTEMS:
            with self.subTest(os=os):
                found = steps(os)
                self.assertEqual(len(found), 3)
                kickers = [re.search(r'<p class="bt-kicker">([^<]+)</p><h3>([^<]+)</h3>', step).groups() for step in found]
                self.assertEqual(kickers, [
                    ("Step 1 · Steam", "Get Civilization VI"),
                    ("Step 2 · CIVVIS", "Download CIVVIS"),
                    ("Step 3 · Play", "Press Play"),
                ])
                buy, get, play = found
                # Column 1: the game, and the expansion the mod is measured on.
                self.assertIn(f'href="{STEAM_CIV6}"', buy)
                self.assertIn(f'href="{STEAM_STORM}"', buy)
                self.assertIn("Gathering Storm", buy)
                # Column 3: Play, and the mod is added for the player.
                self.assertIn("Nothing else to press.", said(play))
                self.assertIn("CIVVIS adds its mod to Civ 6 itself: no Steam Workshop step.", said(play))

    def test_the_downloads_are_the_hotseat_release(self):
        windows, mac = (steps(os)[1] for os, _ in SYSTEMS)
        self.assertIn(f'href="{RELEASE}civvis-hotseat-windows-x86_64.zip"', windows)
        self.assertIn(f'href="{RELEASE}civvis-hotseat-macos-arm64.zip"', mac)
        # The Mac's one line, which skips the security stop, with a button
        # that copies it.
        self.assertIn(
            f"curl -L {RELEASE}civvis-hotseat-macos-arm64.zip -o /tmp/civvis.zip &amp;&amp; "
            "unzip -oq /tmp/civvis.zip -d /Applications &amp;&amp; open /Applications/CIVVIS.app", mac)
        self.assertIn('<button type="button" class="bt-copy" data-copy="bt-mac-line">Copy</button>', mac)

    def test_the_mac_asks_no_permission_for_the_mod(self):
        """The download installs the mod in the user Mods folder Civ VI scans
        (#6531), outside the Civ VI app: the page sends nobody to System
        Settings for it. The security stop of an unsigned download remains."""
        mod = steps("mac")[2]
        for gone in ("App Management", "Open System Settings", "Quit &amp; Reopen", "permission"):
            self.assertNotIn(gone, panel("mac"))
        self.assertEqual(re.findall(r'<span class="bt-ui[^"]*">([^<]+)</span>', mod), ["Remove CIVVIS from Civ VI"],
                         "Play, and the window's remove button: nothing else to press")
        self.assertIn("Open Anyway", panel("mac"))
        self.assertNotIn("App Management", panel("windows"))
        self.assertIn("Run anyway", panel("windows"))

    def test_a_first_run_of_civ_6_is_one_press_of_continue(self):
        """Civ 6 stops on its own start screen the first time it runs and after
        an update of the game; the window says so in these words (#6584), and
        the mod needs nothing started beforehand, on a Mac either."""
        play = PAGE[PAGE.index('<section class="bt-play"'):]
        play = play[:play.index("</section>")]
        first = re.search(r'<p class="bt-after"><b>First time running Civ 6, or just updated it\?</b>(.*?)</p>',
                          play, re.S).group(1)
        said = re.search(r"<q>([^<]+)</q>", first).group(1)
        window = (ROOT / "tools" / "civvis_play_app.py").read_text(encoding="utf-8")
        self.assertIn(f'"{said}"', window, "the window's own title for that screen")
        self.assertEqual(re.findall(r'<span class="bt-ui[^"]*">([^<]+)</span>', first), ["Continue"])
        for os_name, _ in SYSTEMS:
            self.assertNotIn("Start Civ 6 once", panel(os_name))

    def test_then_play_names_the_buttons_in_their_own_words(self):
        play = PAGE[PAGE.index('<section class="bt-play"'):]
        play = play[:play.index("</section>")]
        pressed = re.findall(r'<span class="bt-ui[^"]*">([^<]+)</span>', play)
        for button in ("Play", "Confirm Settings", "Start Game", "Stop CIVVIS"):
            self.assertIn(button, pressed)

    def test_then_play_is_the_quick_game_one_press(self):
        """The download's window starts a quick game unless the player chooses
        their own setup (#6367): step 3 is Play and what follows by itself,
        and Civ VI's two buttons belong to the other choice only."""
        words = window_words()
        play = PAGE[PAGE.index('<section class="bt-play"'):]
        play = play[:play.index("</section>")]
        note = words["QUICK_NOTE"].replace("Civ VI", "Civ 6")
        for os, _ in SYSTEMS:
            with self.subTest(os=os):
                step = steps(os)[2]
                self.assertIn("<h3>Press Play</h3>", step)
                # The quick game is described as the window describes it.
                self.assertIn(note, said(step))
                for button in ("Confirm Settings", "Start Game"):
                    self.assertNotIn(button, step)
        # The other choice, by its name on the window, keeps the two buttons.
        mine = dict(words["SETUPS"])["mine"]
        own = re.search(r'<p class="bt-after"><b>Your own map and leader\?</b>(.*?)</p>', play, re.S).group(1)
        self.assertEqual(re.findall(r'<span class="bt-ui[^"]*">([^<]+)</span>', own),
                         [mine, "Play", "Confirm Settings", "Start Game"])
        # A game hidden behind other windows: the window's sentence, word for
        # word, and no claim that the game comes forward by itself.
        self.assertIn(f"<q>{words['BEHIND_NOTICE']}</q>", play)
        for claim in ("comes to the front", "comes forward", "brings itself"):
            self.assertNotIn(claim, said(play))

    def test_the_opponent_choices_are_the_windows(self):
        words = window_words()
        more = PAGE[PAGE.index('<details class="bt-more">'):]
        more = more[:more.index("</details>")]
        named = re.findall(r'<span class="bt-ui[^"]*">([^<]+)</span>', more)
        for _key, label, _agents in words["OPPONENTS"]:
            with self.subTest(choice=label):
                self.assertIn(label.split(" (")[0], named)
        self.assertIn("--manual-lobby --front-lobby --quick-game", more)

    def test_every_site_list_and_the_simulator_open_it(self):
        for source in SOURCES:
            text = (BETA / source).read_text(encoding="utf-8")
            if '<nav class="site-nav"' not in text:
                continue
            with self.subTest(page=source):
                link = re.search(r'<a class="site-link" href="([^"]*)"([^>]*)>Battle CIVVIS AI in Civ 6 ⚔️</a>', text)
                self.assertIsNotNone(link)
                self.assertTrue(link.group(1).endswith(f"{ADDRESS}/"), link.group(1))
                self.assertNotIn("github.com", link.group(1))
        self.assertRegex(VIEWER, rf'<a class="home-link" id="civ6betalink" href="/{ADDRESS}" target="_top" ')

    def test_the_readme_points_here_for_setup(self):
        # The next heading can change when the simulator is renamed.
        start = README.index('<a id="play-against-civvis-in-your-own-civ-6">')
        title = README.index("\n## ", start) + 1
        self.assertTrue(README.startswith("## Battle CIVVIS AI in Civ 6\n", title))
        section = README[start:README.index("\n## ", title)]
        self.assertIn(f"]({URL})", section[title - start:])
        # Platform commands stay on the linked setup page.
        self.assertNotIn("curl -L", section)
        self.assertNotIn("### Mac", section)
        self.assertNotIn("### Windows", section)
        # Old links to the section still land on it.
        self.assertIn('<a id="play-against-civvis-in-your-own-civ-6"></a>', section)
        self.assertIn('<a id="play-against-civvisai-agents-in-civ-6"></a>', section)


if __name__ == "__main__":
    unittest.main()
