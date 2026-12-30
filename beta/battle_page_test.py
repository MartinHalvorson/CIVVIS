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

So `beta/battle.html`, at `battle-civvis-ai-in-civ-6/`, offers the Workshop
mod first. The desktop app has Windows and Mac tabs with three columns each:
the game on Steam, the CIVVIS download, Play. Every page's site list and the
simulator open it, and the README points to it rather than repeating the
steps.

    python3 beta/battle_page_test.py
"""

from __future__ import annotations

import ast
import html
import json
import pathlib
import re
import sys
import unittest

BETA = pathlib.Path(__file__).resolve().parent
ROOT = BETA.parent
sys.path.insert(0, str(BETA))

from changed_paths import untouched  # noqa: E402

#: What a pull request has to change for the README's setup section to be
#: its doing. The README is edited on `main` directly, with no pull request
#: and so no check (28 times between 2026-11-05 and 12-13), and an edit that
#: drops the section's anchors is a fault on `main`: this job's tests failed
#: on `main` for 25 pushes in three spells on 2026-12-13, and on the pull
#: requests merged with it meanwhile. A pull request that changes neither
#: file is not held to the section; `main` is, on every push.
README_INPUTS = ("README.md", "beta/battle_page_test.py")
README_IS_MAINS = "this pull request does not change the README; main answers for it on every push"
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

    def test_workshop_is_a_visible_choice_before_both_desktop_downloads(self):
        # The Workshop item has one stable ID even when its title changes.
        url = "https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201"
        main = PAGE.split('<main class="shell" id="bt-setup">', 1)[1]
        top = main.split('class="bt-os"', 1)[0]
        self.assertEqual(main.count(url), 1)
        start, stop = top.index('id="steam-workshop"'), top.index('id="desktop-app"')
        # Only the optional lineup and troubleshooting help may collapse.
        guide = top[start:stop].partition("<details")[0]
        self.assertNotIn("<details", top[:start])
        self.assertNotIn(" hidden", guide)
        self.assertIn(f'href="{url}" target="_blank" rel="noopener"', guide)
        for label in ("CIVVIS AI fix", "Steam Workshop", "Public beta", "Subscribe", "Single Player",
                      "Create Game", "Computer", "from Prince up", "Reports", "Global", "Connected"):
            self.assertIn(label, said(guide))
        # The Workshop's version moves on its own (9 on 2026-12-26, with 12
        # written here), so the steps hold for all of them.
        self.assertNotIn("ersion", said(guide).replace("Civilization VI", ""))
        self.assertIn("Choose AI", said(guide))
        self.assertIn("below Game Modes", said(guide))
        self.assertIn("Gathering Storm", said(guide))
        self.assertIn('href="../charts/unreviewed-gen-ai-charts/#civ-fix"', guide)
        self.assertIn("Early mod benchmarks (v4–v8)", said(guide))
        self.assertNotIn('class="bt-copy"', top)  # reserved for the two desktop Copy buttons
        self.assertNotIn(RELEASE, guide)
        self.assertIn("Hot Seat", said(top[stop:]))
        self.assertNotIn("no Steam Workshop step", said(main))

    def test_site_lineup_explains_which_opponents_use_the_app(self):
        card = said(PAGE.split('id="steam-workshop"', 1)[1].split("</section>", 1)[0])
        engine = said(PAGE.split('id="full-engine"', 1)[1].split("</section>", 1)[0])
        intro = said(PAGE.split('id="bt-setup"', 1)[1].split('id="steam-workshop"', 1)[0])
        for fact in ("Additional Content → Mods", "version 13 or later", "all eight CIVVIS strategies",
                     "unit tactics run inside the game", "version 12", "Civ VI moves the units",
                     "desktop app", "Gathering Storm"):
            self.assertIn(fact, intro)
        for status in ("CIVVIS active", "Connected", "CIVVIS app", "CIVVIS stopped"):
            self.assertIn(status, card)
        self.assertIn("keeps its strategy when you reload a save", card)
        self.assertIn("In multiplayer", card)
        self.assertIn("reload the save", engine)
        self.assertNotIn("A Civ 6 mod cannot start a program", engine)
        self.assertIn("leaves combat to the game", card)
        self.assertIn("version 12 or later of the mod and the latest app", engine)
        self.assertIn("same planners that play on civvis.ai", engine)
        self.assertNotIn("default mix", engine)

    def test_workshop_help_names_the_menu_choices_and_fallback(self):
        card = PAGE.split('id="steam-workshop"', 1)[1].split("</section>", 1)[0]
        extra = card.split('<details class="bt-ai-help">', 1)[1].split("</details>", 1)[0]
        self.assertRegex(extra, r"<summary\b[^>]*>")
        for label in ("Advanced Setup", "Choose AI above Game Difficulty", "Standard Rules", "Rise and Fall",
                      "From Prince up", "CIVVIS and Firaxis opponents the same difficulty bonuses",
                      "Firaxis (original AI)", "CIVVIS + Firaxis", "at least two",
                      "Computer", "Additional Content → Mods", "CIVVIS AI fix"):
            self.assertIn(label, said(extra))
        self.assertNotIn(" hidden", card)

    def test_extended_workshop_help_explains_the_mix_and_mode_limits(self):
        card = PAGE.split('id="steam-workshop"', 1)[1].split("</section>", 1)[0]
        main, details = card.split('<details class="bt-ai-help">', 1)
        tips = said(details.split("</details>", 1)[0])
        for fact in ("five Computer opponents", "all victory types", "Local Hot Seat",
                     "experimental", "Internet, LAN and Play by Cloud", "Firaxis is the default",
                     "the host can opt into", "version 10", "Version 9", "Ancient Era starts",
                     "Advanced Setup → CIVVIS bonuses", "Lv 4 (Prince) - No bonuses", "Lv 8 (Deity)"):
            self.assertIn(fact, tips)
            self.assertNotIn(fact, said(main))
        self.assertIn("Additional Content → Mods shows your version. From version 12 the default is CIVVIS - civvis.ai lineup. "
                      "In earlier versions it is CIVVIS - Mixed AI Strategies.", tips)

    def test_newcomer_pillars_expectations_and_strategy_roster_are_present(self):
        hero = said(PAGE.split('id="bt-setup"', 1)[1].split('id="steam-workshop"', 1)[0])
        for phrase in ("Full AI engine inside Civ VI", "Fair play, zero hidden cheats",
                       "Purpose-built victory strategies", "fog of war",
                       "no modded units or balance changes",
                       "replaces the AI brain itself",
                       "beating Lv 8 Deity with zero AI bonuses",
                       "open-source simulator (civvis.ai)"):
            self.assertIn(phrase, hero)
        card = PAGE.split('id="steam-workshop"', 1)[1].split("</section>", 1)[0]
        visible = said(card.split('<details class="bt-ai-help">', 1)[0])
        for note in (
            "CIVVIS ready",
            "What to expect between turns",
            "pan or zoom",
            "select a unit",
            "HUD and audio normally stay steady",
            "Fair trades & turn speed tips",
            "push back against runaway leaders",
            "Faster CIVVIS turns",
            "Built-in victory threat alerts",
            "Germany Needs One More Launch",
            "Portrait hover & offline Your Elo",
            "Lv 4 (Prince, no bonuses) CIVVIS MoonshotFactory",
            "Your Elo · 1580",
        ):
            self.assertIn(note, visible)
        self.assertIn(".bt-workshop .bt-sep { display: none; }", PAGE)
        source = (ROOT / "src" / "strategies.rs").read_text(encoding="utf-8")
        by_name = re.search(r"BY_NAME_ONLY: &\[&str\] = &\[([^\]]*)\]", source)[1]
        deployed = [re.search(r'handle: "(\w+)"', row).group(1)
                    for row in re.findall(r"PlayerStrategy \{([^{}]*)\}", source)
                    if "chassis: Chassis::Deployment" in row and re.search(r'id: ("\w+")', row).group(1) not in by_name]
        self.assertEqual(len(deployed), 8)
        roster = said(card.split('<ul class="bt-roster">', 1)[1].split("</ul>", 1)[0])
        for handle in deployed:
            self.assertIn(handle, roster)
        strategies_box = said(card.split('id="strategies"', 1)[1].split("</details>", 1)[0])
        for former in ("formerly HolyRoller", "TouristTrap", "ProdMaxxer", "MoonshotMaven"):
            self.assertIn(former, strategies_box)
        self.assertIn('href="../charts/elo-rankings/"', card)
        self.assertIn('href="../charts/win-analytics/"', card)
        bonus_sql = (ROOT / "tools" / "civ6_control" / "rivals" / "CivvisBonusOptions.sql").read_text(encoding="utf-8")
        sql_bonuses = re.findall(
            r"\('CivvisBonusLevels',\s*'(?:fair4|ai4|ai5|ai6|ai7|ai8|lv9|lv10)',\s*'([^']+)'",
            bonus_sql,
        )
        self.assertEqual(len(sql_bonuses), 8)
        bonus_table = said(card.split('<table class="bt-bonus-tbl">', 1)[1].split("</table>", 1)[0])
        for label in sql_bonuses:
            self.assertIn(label, bonus_table)
        self.assertIn("Compare independent CIVVIS bonus levels", said(card))
        self.assertIn("Strongest", said(card))
        self.assertIn("three, five, seven, or nine opponents", said(card))
        self.assertIn("if (hash) openTarget(hash);", PAGE)
        self.assertIn("CIVVIS last sightings", said(card))
        self.assertIn("Quick troubleshooting & FAQ", said(card))
        self.assertIn("Does this mod change Civ VI rules, units, civs, or game balance?", said(card))
        self.assertIn("How does the civvis.ai simulator relate to the Steam Workshop mod?", said(card))
        self.assertIn("top-right toolbar in Civ VI", visible)
        self.assertIn("Do CIVVIS AI opponents cheat or get extra bonuses?", said(card))
        self.assertIn("Workshop updates are tested so existing CIVVIS saves keep loading cleanly", said(card))
        self.assertIn("Which rulesets, expansions & game modes work?", said(card))
        self.assertIn("CIVVIS partial", said(card))
        self.assertIn("Turns feel slow late game or HUD flashes between turns?", said(card))
        self.assertIn("without map flicker or opponent unit sounds", said(card))
        self.assertIn("1v1 and last-opponent turns", said(card))
        self.assertIn("Hide HUD between turns", said(card))
        self.assertIn("Built-in victory warnings", said(card))
        self.assertIn("pause the game", said(card))
        self.assertIn("not an LLM", said(card))
        self.assertIn("no API keys", said(card))
        self.assertEqual(len(re.findall(r'<li class="bt-ws-step">', card)), 3)
        self.assertIn(".bt-statuses li { display: grid; grid-template-columns: 98px minmax(0, 1fr);", PAGE)
        self.assertEqual(len(re.findall(r'<div class="bt-screen">', card)), 3)
        self.assertIn('class="bt-mock-box" aria-hidden="true">✓</span> <span>Show CIVVIS strategies</span>', card)
        self.assertIn("What you'll see inside Civilization VI", visible)
        self.assertIn("all 8 strategy playbooks", visible)
        self.assertIn("Match its city count early, watch which districts it stacks to spot its pivot, and keep pace in Science.", said(card))
        self.assertIn("Victory/Defeat", visible)
        self.assertIn("win/loss stakes", visible)
        self.assertIn("Win 1720 / Loss 1390", visible)
        self.assertIn('title="Expand playbooks and counterplay tips for all eight built-in CIVVIS AI strategies"', card)
        self.assertIn('title="Expand answers on Civ VI rules, how the simulator relates to the Steam mod, LLM/offline myths, fair play, first-game difficulty, rulesets, mod compatibility, and Reports statuses"', card)
        self.assertIn("Which difficulty should I pick first?", said(card))
        self.assertIn("What difficulty should I pick for my first game?", said(card))
        self.assertIn("First match? Try zero-bonus Prince first (see bonus tiers).", visible)
        self.assertIn("Better Balanced Game (BBG)", said(card))
        self.assertIn("Tech and Civic Shuffle", said(card))
        self.assertIn('<a class="bt-jump" href="#faq"', PAGE)
        self.assertIn('<span class="bt-stat-pill is-ready">CIVVIS ready</span>', card)
        self.assertIn("optional — not needed for Single Player", said(PAGE))
        self.assertIn("Runs the same CIVVIS planner natively", said(PAGE))
        self.assertRegex(PAGE, r'<a class="foot-link is-workshop" href="#steam-workshop" title="[^"]+">')
        self.assertIn("almost always stays flicker-free", visible)
        self.assertNotIn("in v17+,", visible)
        self.assertEqual(PAGE.count("under <b>Reports → Global</b> in the top-right toolbar"), 2)
        self.assertIn("CQUI", said(card))
        self.assertIn("first 11 CIVVIS opponents", said(card))
        self.assertIn("online multiplayer without their consent.", said(PAGE))
        for col in ("CIVVIS bonuses option", "Sci / Cul / Faith", "Prod / Gold", "Unit XP", "Combat", "Extra starting units &amp; notes"):
            self.assertRegex(card, rf'<th scope="col"[^>]*title="[^"]+">{re.escape(col)}</th>')
        compare_html = PAGE.split('id="ai-compare"', 1)[1].split("</section>", 1)[0]
        for col in ("Feature", "Stock Firaxis AI", "CIVVIS AI fix"):
            self.assertRegex(compare_html, rf'<th scope="col"[^>]*title="[^"]+">{re.escape(col)}</th>')
        self.assertIn('title="Open CIVVIS AI fix (Steam Workshop ID 3859997201) in a new tab"', card)
        self.assertIn('title="Jump to the optional Windows and macOS desktop app install steps"', PAGE)
        self.assertIn('title="Share or copy this setup link so you can open it on your computer"', PAGE)
        self.assertIn('title="Expand platform requirements, opponent presets, companion UI mods, and building from source">Good to know</summary>', PAGE)
        compare = said(PAGE.split('id="ai-compare"', 1)[1].split("</section>", 1)[0])
        for phrase in ("How CIVVIS AI fix compares", "1. Fog of war enforced",
                       "2. CIVVIS engine plans offline", "3. Civ VI validates every rule",
                       "Stock Firaxis AI", "Weight-tweak AI mods (RomanHoliday's AI Rework / RHAI, Real Strategy, AI+)",
                       "Nudges Civ VI's built-in AI priorities",
                       "CIVVIS's own AI engine", "replaces the AI brain",
                       "Zero hidden cheats, full fog of war",
                       "proven beating Lv 8 Deity with zero AI bonuses",
                       "no rule/balance changes",
                       "8 distinct strategies built and tested across millions of simulator games",
                       "In-game tools & alerts", "Offline Your Elo",
                       "Install free Steam Workshop mod (3 steps)",
                       "Meet all 8 strategies", "Compare bonus tiers"):
            self.assertIn(phrase, compare)
        for anchor in ('id="strategies"', 'id="bonus-levels"', 'id="faq"'):
            self.assertIn(anchor, card)
        hero = PAGE[PAGE.index('<div class="bt-hero">'):PAGE.index('<section id="steam-workshop"')]
        for href in ('href="#steam-workshop"', 'href="#strategies"', 'href="#bonus-levels"', 'href="#ai-compare"', 'href="#desktop-app"'):
            self.assertIn(href, hero)

    def test_structured_search_metadata_is_valid_json_ld(self):
        match = re.search(r'<script type="application/ld\+json">\s*(\{.*?\})\s*</script>', PAGE, re.S)
        self.assertIsNotNone(match, "missing JSON-LD block")
        doc = json.loads(match.group(1))
        self.assertEqual(doc["@context"], "https://schema.org")
        by_type = {node["@type"]: node for node in doc["@graph"]}
        app = by_type["SoftwareApplication"]
        self.assertEqual(app["name"], "CIVVIS AI fix")
        self.assertTrue(app["isAccessibleForFree"])
        self.assertEqual(app["url"], URL)
        self.assertEqual(app["downloadUrl"], "https://steamcommunity.com/sharedfiles/filedetails/?id=3859997201")
        faq = by_type["FAQPage"]["mainEntity"]
        self.assertGreaterEqual(len(faq), 10)
        joined = " ".join(q["name"] + " " + q["acceptedAnswer"]["text"] for q in faq)
        for fact in ("zero modded units", "open-source test lab", "deterministic", "fog of war", "first game", "Standard Rules", "Quick Deals", "Better Balanced Game (BBG)", "Tech and Civic Shuffle", "CQUI", "first 11 CIVVIS opponents", "RomanHoliday", "CIVVIS partial", "Faster CIVVIS turns", "optional desktop app"):
            self.assertIn(fact, joined)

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

    def test_a_phone_is_told_what_can_be_done_from_it(self):
        note = re.search(r'<div class="bt-phone" id="bt-phone" hidden>(.*?)</div>', PAGE, re.DOTALL)
        self.assertIsNotNone(note, "the note is there, and a computer never sees it")
        self.assertIn("subscribe on Steam from here", note.group(1))
        self.assertIn("Send this page to my computer", note.group(1))
        self.assertLess(note.start(), PAGE.index('id="steam-workshop"'))
        self.assertIn('note.hidden = false;', PAGE)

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
                self.assertIn("CIVVIS app", said(play))
                self.assertIn("Reports → Global", said(play))
                self.assertIn("Nothing else to press.", said(play))
                self.assertIn("The desktop app installs its own mod.", said(play))

    def test_the_downloads_are_the_hotseat_release(self):
        windows, mac = (steps(os)[1] for os, _ in SYSTEMS)
        self.assertIn(f'href="{RELEASE}civvis-hotseat-windows-x86_64.zip"', windows)
        self.assertIn(f'href="{RELEASE}civvis-hotseat-macos-arm64.zip"', mac)
        # Both platforms offer a single copyable terminal/PowerShell install command
        # that fetches cleanly without browser quarantine/Mark-of-the-Web.
        self.assertIn(
            # A failed download ends the line before the installed copy is removed. PowerShell 5's
            # progress bar made the 32 MB take 120 s instead of 2 (measured 2026-12-25).
            '&amp; { $ErrorActionPreference="Stop"; $ProgressPreference="SilentlyContinue"; '
            '$d="$env:LOCALAPPDATA\\CIVVIS"; $z="$env:TEMP\\civvis.zip"; $a="x86_64"; '
            # The computer's own processor, also in a shell that runs emulated.
            'if ((Get-ItemProperty "HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment")'
            '.PROCESSOR_ARCHITECTURE -eq "ARM64") { $a="arm64" }; '
            f'Invoke-WebRequest "{RELEASE}civvis-hotseat-windows-$a.zip" -OutFile $z -UseBasicParsing; '
            # Before the old copy goes: Windows will not replace a running program,
            # and the half that was replaced did not start.
            'Get-Process CIVVIS,civvis-hotseat -EA 0 | Stop-Process -Force; Start-Sleep 1; '
            'Remove-Item "$d\\civvis-hotseat" -Recurse -Force -EA 0; '
            'Expand-Archive $z $d -Force; Remove-Item $z; '
            'Start-Process "$d\\civvis-hotseat\\CIVVIS.exe" }', windows)
        self.assertIn('<button type="button" class="bt-copy" data-copy="bt-win-line" title="Copy the PowerShell install command to your clipboard">Copy</button>', windows)
        self.assertIn(
            f"curl -fSL {RELEASE}civvis-hotseat-macos-arm64.zip -o /tmp/civvis.zip &amp;&amp; "
            "rm -rf /Applications/CIVVIS.app &amp;&amp; ditto -xk /tmp/civvis.zip /Applications &amp;&amp; "
            "rm -f /tmp/civvis.zip &amp;&amp; open -n /Applications/CIVVIS.app", mac)
        self.assertIn('<button type="button" class="bt-copy" data-copy="bt-mac-line" title="Copy the macOS Terminal install command to your clipboard">Copy</button>', mac)

    def test_the_build_finds_the_download_in_the_windows_line(self):
        """The build installs with the page's line and puts its own archive in
        place of the download. When only the page's words changed (#10046), both
        Windows builds failed (run 51857658132) and no pull request had said so."""
        flow = (ROOT / ".github/workflows/hotseat-bundle.yml").read_text(encoding="utf-8")
        fetch, = re.findall(r"^          \$fetch = '([^'\n]+)'$", flow, re.M)
        line, = re.findall(r'<pre id="bt-win-line">([^<]+)</pre>', PAGE)
        self.assertEqual(html.unescape(line).count(fetch + "; "), 1)

    def test_every_archive_the_release_holds_is_offered(self):
        """The one for Windows on ARM was not (to 2026-12-23): those PCs were
        sent the Intel one, which runs there emulated."""
        flow = (ROOT / ".github/workflows/hotseat-bundle.yml").read_text(encoding="utf-8")
        built = re.findall(r"^          - os: \S+\n            name: (\S+)$", flow, re.M)
        self.assertGreaterEqual(len(built), 3)
        offered = set(re.findall(re.escape(f'href="{RELEASE}civvis-hotseat-') + r'([a-z0-9_-]+)\.zip"', PAGE))
        self.assertEqual(offered, set(built))

    def test_setup_selections_standard_mods_and_bbs_are_described(self):
        for os_name, _ in SYSTEMS:
            with self.subTest(os=os_name):
                step = said(steps(os_name)[2])
                for phrase in ("Leader / Civ", "Difficulty", "Game speed", "Map", "Map size",
                               "7 standard UI mods", "Better Balanced Starts (BBS)"):
                    self.assertIn(phrase, step)
        more = said(PAGE.split('<details class="bt-more">', 1)[1].split("</details>", 1)[0])
        for phrase in ("Quick Deals", "Detailed Map Tacks", "Extended Policy Cards",
                       "Better Report Screen", "Better Trade Screen",
                       "Better Builder Charges Tracking", "Sukritact's Simple UI Adjustments",
                       "Better Balanced Starts (BBS)"):
            self.assertIn(phrase, more)

    def test_the_mac_asks_no_permission_for_the_mod(self):
        """The download installs the mod in the user Mods folder Civ VI scans
        (#6531), outside the Civ VI app: the page sends nobody to System
        Settings for it. The security stop of an unsigned download remains."""
        mod = steps("mac")[2]
        for gone in ("App Management", "Open System Settings", "Quit &amp; Reopen", "permission"):
            self.assertNotIn(gone, panel("mac"))
        self.assertEqual(re.findall(r'<span class="bt-ui[^"]*">([^<]+)</span>', mod), ["Single Player", "Remove CIVVIS from Civ VI"],
                         "the choice of Single Player, Play, and the window's remove button: nothing else to press")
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
                if source != "battle.html":
                    tip = re.search(r'title="([^"]+)"', link.group(2))
                    self.assertIsNotNone(tip)
                    for name in ("Steam Workshop", "Single Player", "Hot Seat"):
                        self.assertIn(name, tip.group(1))
        self.assertRegex(VIEWER, rf'<a class="home-link" id="civ6betalink" href="/{ADDRESS}" target="_top" ')

    def test_the_readme_points_here_for_setup(self):
        if untouched(*README_INPUTS):
            raise unittest.SkipTest(README_IS_MAINS)
        # The anchors and setup links are stable. The owner chooses the headings.
        start = README.index('<a id="play-against-civvis-in-your-own-civ-6">')
        title = README.index("\n## ", start) + 1
        section = README[start:README.index("\n## ", title)]
        # A link to the page, or to one of its two tabs: the page opens on
        # the system a link names (`#windows`, `#mac`; the script at the
        # foot of beta/battle.html).
        tabs = "|".join(os for os, _ in SYSTEMS)
        self.assertRegex(section[title - start:], rf"\]\({re.escape(URL)}(?:#(?:{tabs}))?\)")
        for named in re.findall(rf"\]\({re.escape(URL)}#([^)]*)\)", section):
            self.assertIn(named, [os for os, _ in SYSTEMS], "a link names a tab the page has not got")
            self.assertIn(f'data-os="{named}"', PAGE)
        self.assertIn("location.hash.slice(1).toLowerCase()", PAGE)
        # And it brings that system's steps into view, below the Steam mod as
        # they are. Until 2026-12-26 the reader was left at the top. The last
        # thing the script does with the page: what a phone is shown moves it.
        self.assertIn('id="desktop-app"', PAGE)
        self.assertIn('if (named() && note.hidden) document.getElementById("desktop-app").scrollIntoView();', PAGE)
        self.assertGreater(PAGE.index("\n    arrive();\n"), PAGE.index("note.hidden = false;"))
        # Platform commands stay on the linked setup page.
        self.assertNotIn("curl -L", section)
        self.assertNotIn("### Mac", section)
        self.assertNotIn("### Windows", section)
        # Old links to the section still land on it.
        self.assertIn('<a id="play-against-civvis-in-your-own-civ-6"></a>', section)
        self.assertIn('<a id="play-against-civvisai-agents-in-civ-6"></a>', section)


class TheReadmeSectionHoldsWhoeverChangedTheReadme(unittest.TestCase):
    """A README edited on `main` is `main`'s to answer for, and the pull
    request that edits it is that pull request's."""

    # Not the real README: these must hold on a day when it is the one at
    # fault, which is the day they are for.
    GOOD = (
        "# CIVVIS\n\nWatch it play.\n\n"
        '<a id="play-against-civvis-in-your-own-civ-6"></a>\n'
        '<a id="play-against-civvisai-agents-in-civ-6"></a>\n'
        f"## Battle CIVVIS AI in Civ 6\n\n[Set it up]({URL}).\n\n## Licence and trademarks\n\nMIT.\n"
    )
    CUT = "# CIVVIS\n\nWatch it play.\n"

    def outcome(self, readme, changed):
        """How the section's test ends with `readme` as the README, on a
        pull request that changes `changed` (None: no list, as on `main`)."""
        import os
        import tempfile
        from unittest import mock

        import changed_paths

        environ = {name: value for name, value in os.environ.items() if name != changed_paths.ENV}
        with tempfile.TemporaryDirectory() as folder:
            if changed is not None:
                listing = pathlib.Path(folder) / "changed-paths"
                listing.write_text("".join(path + "\n" for path in changed), encoding="utf-8")
                environ[changed_paths.ENV] = str(listing)
            result = unittest.TestResult()
            with mock.patch.object(sys.modules[__name__], "README", readme), \
                    mock.patch.dict(os.environ, environ, clear=True):
                SetupPage("test_the_readme_points_here_for_setup").run(result)
        if result.failures or result.errors:
            return "failed"
        return "skipped" if result.skipped else "passed"

    def test_main_and_the_pull_request_that_changes_it_are_held_to_it(self):
        for changed in (None, ["README.md"], ["src/game.rs", "README.md"], ["beta/battle_page_test.py"]):
            with self.subTest(changed=changed):
                self.assertEqual(self.outcome(self.GOOD, changed), "passed")
                self.assertEqual(self.outcome(self.CUT, changed), "failed")

    def test_the_owner_can_retitle_the_section_but_the_setup_link_must_work(self):
        renamed = self.GOOD.replace("Battle CIVVIS AI in Civ 6", "Play against the AI")
        self.assertEqual(self.outcome(renamed, None), "passed")
        self.assertEqual(self.outcome(renamed.replace(URL, URL + "#missing"), None), "failed")

    def test_a_pull_request_that_changes_neither_is_not(self):
        for changed in (["src/game.rs"], ["docs/README.md", "beta/battle.html"], []):
            with self.subTest(changed=changed):
                self.assertEqual(self.outcome(self.CUT, changed), "skipped")
                self.assertEqual(self.outcome(self.GOOD, changed), "skipped")

    def test_only_this_one_test_stands_down(self):
        """Everything else here reads the page and the site, which a pull
        request is always held to."""
        source = pathlib.Path(__file__).read_text(encoding="utf-8")
        self.assertEqual(source.count("\n        if untouched(*README_INPUTS):\n"), 1)
        self.assertEqual(README_INPUTS, ("README.md", "beta/battle_page_test.py"))
        body = source.split("    def test_the_readme_points_here_for_setup(self):\n", 1)[1]
        self.assertTrue(body.startswith(
            "        if untouched(*README_INPUTS):\n            raise unittest.SkipTest(README_IS_MAINS)\n"))


if __name__ == "__main__":
    unittest.main()
