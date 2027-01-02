"""The default Workshop item works from its subscription folder by itself."""

from __future__ import annotations

import io
import json
import os
import re
import sqlite3
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from contextlib import closing, redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ai_bonuses  # noqa: E402
from civ6_control import install, rivals, solo, workshop  # noqa: E402
from civ6_control.rivals import priorities, verify  # noqa: E402

try:
    from lupa.lua51 import LuaRuntime
except ImportError:
    LuaRuntime = None  # control-mod runs the same test with lua5.1


class RivalsBuild(unittest.TestCase):
    def setUp(self):
        # Exercise the real subscription assembly. Translation and replay have a separate suite.
        pages = {"CivvisPlanner.lua": 'include("CivvisPlanner0000")', "CivvisPlanner0000.lua": "-- page"}
        compiler = patch("workshop_planner.certified", return_value=(pages, {}))
        compiler.start()
        self.addCleanup(compiler.stop)
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.stage = Path(tmp.name) / "Workshop folder"
        self.content = self.stage / "content"

    def cli(self, *args):
        with redirect_stdout(io.StringIO()):
            self.assertEqual(workshop.main([str(a) for a in args]), 0)

    def test_only_game_files_in_the_default_subscription(self):
        with patch.object(workshop, "publish", side_effect=AssertionError), \
             patch.object(workshop, "shared_db", side_effect=AssertionError):
            self.cli("build", self.content)
        manifest, = self.content.glob("*.modinfo")
        mod = ET.parse(manifest).getroot()
        self.assertEqual(mod.get("id"), rivals.MOD_ID)
        self.assertNotEqual(mod.get("id"), workshop.MOD_ID)
        self.assertEqual(mod.findtext("Properties/EnabledByDefault"), "1")
        self.assertIsNone(mod.find("Dependencies"))
        # Only optional Quick Deals contexts are replaced, and only when Quick Deals is in use.
        # No stock Civ VI UI screen is ever replaced.
        replaces = mod.findall(".//ReplaceUIScript")
        self.assertEqual(
            {(r.get("criteria"), r.findtext("Properties/LuaContext"), r.findtext("Properties/LuaReplace"))
             for r in replaces},
            {("CivvisQuickDealsActive", ctx, rivals.QUICK_DEALS_SCREEN) for ctx in rivals.QUICK_DEALS_CONTEXTS},
        )
        qd_criteria = mod.find("./ActionCriteria/Criteria[@id='CivvisQuickDealsActive']")
        self.assertIsNotNone(qd_criteria)
        self.assertEqual(qd_criteria.findtext("ModInUse"), install.QUICK_DEALS_MOD_ID)
        refs = {m.get("id") for m in mod.findall("./References/Mod")}
        self.assertIn(install.QUICK_DEALS_MOD_ID, refs)
        listed = {p.text for p in mod.findall("Files/File")}
        self.assertEqual(listed, {p.name for p in self.content.iterdir()} - {manifest.name})
        actions = mod.findall("./FrontEndActions/*/File") + mod.findall("./InGameActions/*/File")
        contexts = {f"{Path(f.text).stem}.lua" for f in actions if f.text.endswith(".xml")}
        self.assertEqual({f.text for f in actions} | contexts, listed)
        engine = solo.payload(embedded=True)
        self.assertLess(engine.keys(), listed)
        self.assertIn("CivvisPlanner.lua", listed)
        self.assertIn("CivvisPlanner0000.lua", listed)
        self.assertIn('include("CivvisPlanner")', (self.content / "CivvisSoloMark.lua").read_text())
        for path in self.content.iterdir():
            self.assertIn(path.suffix, {".xml", ".lua", ".modinfo", ".sql"})
            text = path.read_text(encoding="utf-8")
            if path.name in engine:
                continue  # `test_the_engines_seats_sleep_without_the_app`
            self.assertNotRegex(text, r"(?i)github|ATTACH DATABASE|RequireHarness|OrdersDb|\.sqlite|https?://")
            if path.suffix == ".lua":
                self.assertLess(path.stat().st_size, install.LUA_SIZE_KNOWN_GOOD)
                self.assertNotRegex(text, r"\b_G\b|\bio\.|loadfile\(|dofile\(|DB\.Query")
            if path.suffix == ".xml":
                ET.parse(path)
        gameplay = (self.content / "CivvisRivals.lua").read_text(encoding="utf-8")
        changes = re.findall(r"[:.]((?:Set|Change|Init|Create|Kill|Attach|Grant|Reveal|Restore|Finish|Trigger"
                             r"|Add(?=\w)|Give|Found|Place|Move)\w*)\(", re.sub(r"--.*", "", gameplay))
        # Choosing what to research or progress is a move every player has.
        # Those are the only orders on it the script gives, each in one
        # place, and only for a technology or civic the game says this rival
        # can take now. Everything else that changes a game (yields, technologies,
        # civics, boosts) stays out.
        # Civ VI ignores the interface's orders to a rival's units, purse and envoys,
        # so Work.lua carries those out, each in one place, for what they cost a player.
        once = {"SetResearchingTech", "SetProgressingCivic", "AttachModifierByID", "MoveUnit", "PlaceUnit", "ChangeMovesRemaining", "SetImprovementType", "Create", "FoundPantheon"}
        self.assertEqual(set(changes), once | {"SetProperty", "SetFavoredYield", "FinishMoves", "Kill"})
        self.assertEqual({name: changes.count(name) for name in once}, dict.fromkeys(once, 1))
        for told in (
            # A tile of a walk costs its moves, and what is left is what the unit had less that price.
            "local due = math.max(0, had - cost) - unit:GetMovesRemaining()",
            "unit:ChangeMovesRemaining(due)",
            # An improvement only where the game lets this rival build it, for one charge of the Builder.
            "if ImprovementBuilder.CanHaveImprovement(plot, job.build, player:GetTeam()) then ImprovementBuilder.SetImprovementType(plot, job.build, id) end",
            "if unit:GetBuildCharges() > used then UnitManager.FinishMoves(unit) else UnitManager.Kill(unit) end",
            # A city only where the game allows one, for the Settler.
            "if cities:IsValidFoundLocation(goal:GetX(), goal:GetY()) then\n"
            "                local before = cities:GetCount()\n"
            "                cities:Create(goal:GetX(), goal:GetY())\n"
            "                founded = cities:GetCount() > before\n"
            "                if founded then UnitManager.Kill(unit) end",
            # A pantheon once it has the Faith: the call takes the price itself.
            "if own:GetPantheon() >= 0 or not own:CanCreatePantheon() then return end",
            "if own:GetFaithBalance() < price then return end",
            "beliefs:FoundPantheon(id, choice.Index)",
        ):
            self.assertEqual(gameplay.count(told), 1, told)
        # And the yield buttons of its own cities' panel, on and off (Focus.lua).
        self.assertEqual(re.findall(r"citizens:SetFavoredYield\(YieldTypes\.(\w+), \w+\)", gameplay), ["GOLD", "PRODUCTION"])
        self.assertEqual(changes.count("SetFavoredYield"), 2)
        # Its own opinion of a leader about to win, and no other modifier: the
        # rows it names (test_ruleset_filter...) change nothing but that opinion.
        self.assertIn('local opinion = "CIVVIS_FEARS_" ..', gameplay)
        self.assertIn("player:AttachModifierByID(opinion)", gameplay)
        # And a war, of a kind the diplomacy screen's own check allows this rival.
        self.assertEqual(gameplay.count("DeclareWarOn("), 1)
        self.assertRegex(gameplay, r"local war = warOrder\(player:GetID\(\), target\)\n"
                                   r"    if war then diplo:DeclareWarOn\(target, war, true\) end")
        self.assertIn("diplo.IsDiplomaticActionValid", (self.content / "CivvisReport.lua").read_text(encoding="utf-8"))
        self.assertRegex(gameplay, r"local order = researchOrder\(player:GetID\(\), techs, choice and choice\.lastPoint\)\n"
                                   r"    if order then techs:SetResearchingTech\(order\) end")
        chosen = re.search(r"local function researchOrder\(.*?\nend\n", gameplay, re.S).group()
        self.assertIn("and techs:CanResearch(index) and", chosen)
        self.assertIn("if techs:CanResearch(point.Index) then return point.Index end", chosen)
        self.assertRegex(gameplay, r"local order = civicOrder\(player:GetID\(\), culture, .*\)\n"
                                   r"    if order then culture:SetProgressingCivic\(order\) end")
        chosen_civic = re.search(r"local function civicOrder\(.*?\nend\n", gameplay, re.S).group()
        self.assertIn("and civicOpen(id, index) and", chosen_civic)
        self.assertIn("if civicOpen(id, point.Index) then return point.Index end", chosen_civic)
        # The game script has no such call: asking it there switched every order off.
        code = re.sub(r"--.*", "", (rivals.SOURCE / "Civics.lua").read_text(encoding="utf-8"))
        self.assertNotIn("CanProgress", code)
        civics_data = json.loads((rivals.DATA / "civics.json").read_text(encoding="utf-8"))
        known_civics = {"CIVIC_" + key.upper() for key in civics_data}
        referenced = set(re.findall(r'"(CIVIC_[A-Z0-9_]+)"', (rivals.SOURCE / "Civics.lua").read_text(encoding="utf-8")))
        self.assertTrue(referenced, "expected civic goals in Civics.lua")
        self.assertEqual(referenced - known_civics, set(), "unknown civic name in Civics.lua")

    def test_players_see_one_name_everywhere(self):
        # Internal filenames stay stable for saves. The listing uses the current name.
        self.assertEqual(rivals.NAME, "CIVVIS AI fix")
        shipped = {name: text for name, text in rivals.files().items()}
        for name in ("CivvisRivals.modinfo", "CivvisSetup.sql", "CivvisReport.xml", "CivvisRivals.lua"):
            self.assertIn(rivals.NAME, shipped[name], name)
        for name, text in shipped.items():
            self.assertNotRegex(text, r"CIVVIS Rivals|(?<![A-Za-z])Rivals (?:add|adapt|answer|cannot|leaves|is )|R I V A L S", name)
        self.assertIn(rivals.NAME, rivals.DESCRIPTION)
        self.assertNotRegex(rivals.DESCRIPTION, r"(?i)\brivals?\b")
        for note in ("CIVVIS ready", "CIVVIS active", "Built-in victory warnings", "Hide HUD between turns"):
            self.assertIn(note, rivals.DESCRIPTION)
        self.assertIn(rivals.NAME, rivals.PUBLIC_DESCRIPTION)
        self.assertNotRegex(rivals.PUBLIC_DESCRIPTION, r"(?i)\brivals?\b")

    def test_workshop_page_explains_key_newcomer_details_cleanly(self):
        page = rivals.PUBLIC_DESCRIPTION
        self.assertLessEqual(len(page.encode("utf-8")), 7999)
        self.assertNotIn("&amp;", page)  # Steam BBCode renders literal ampersands.
        version = ET.parse(rivals.SOURCE / rivals.MANIFEST).getroot().get("version")
        self.assertEqual(re.findall(r"\[h2\]What changed in version (\d+)\[/h2\]", page), [version])
        # Test the path a subscriber follows. The full strategy roster belongs
        # in the in-game picker, checked against the deployed strategies below.
        intro, start, options = page.split("[h2]", 2)
        for phrase in (
            "Single Player",
            "fog of war",
            "deterministic game AI",
            "not an LLM",
            "offline",
            "No external app",
            "[list]",
            "Real victory plans, zero hidden cheats",
            "100% offline inside Civ VI (not an LLM)",
            "Choose your exact challenge",
            "Lv 4 (Prince) - No bonuses",
        ):
            self.assertIn(phrase, intro)
        self.assertNotIn("Trained", intro)
        self.assertEqual(start.count("[olist]"), 1)
        steps = start.partition("[olist]")[2].partition("[/olist]")[0].split("[*]")[1:]
        self.assertEqual(len(steps), 3)
        self.assertIn("Subscribe", steps[0])
        for label in ("Single Player → Create Game", "Choose AI", "CIVVIS - civvis.ai lineup", "Computer", "Lv 4 (Prince) - No bonuses"):
            self.assertIn(label, steps[1])
        self.assertIn("Reports → Global", steps[2])
        self.assertIn("CIVVIS active", steps[2])
        self.assertIn("CIVVIS ready", steps[2])
        self.assertIn("live win/loss stakes", steps[2])
        self.assertIn("Victory/Defeat", steps[2])
        self.assertNotIn("Reports → Global → CIVVIS AI fix", steps[2])
        self.assertIn("Additional Content → Mods", start)
        for tag in ("h2", "olist", "list", "b", "url"):
            self.assertEqual(page.count("[url=" if tag == "url" else f"[{tag}]"), page.count(f"[/{tag}]"), tag)
        for essential in (
            "[url=https://civvis.ai/]",
            "[url=https://civvis.ai/battle-civvis-ai-in-civ-6/]",
            "[url=https://civvis.ai/battle-civvis-ai-in-civ-6/#strategies]",
            "[url=https://civvis.ai/battle-civvis-ai-in-civ-6/#bonus-levels]",
            "[url=https://civvis.ai/battle-civvis-ai-in-civ-6/#faq]",
            "[url=https://civvis.ai/charts/elo-rankings/]",
            "[url=https://civvis.ai/charts/win-analytics/]",
            "CIVVIS - Mixed AI Strategies",
            "Strongest",
            "CIVVIS + Firaxis",
            "Firaxis (original AI)",
            "CIVVIS bonuses",
            "Match game difficulty",
            "Lv 4 (Prince) - No bonuses",
            "Faster CIVVIS turns",
            "CIVVIS competition tactics",
            "CIVVIS open playbooks",
            "CIVVIS last sightings",
            "Hide HUD between turns",
            "Built-in victory warnings",
            "Quick Deals",
            "Saves",
            "Hot Seat",
            "experimental network play",
            "CIVVIS ready",
            "CIVVIS partial",
            "Connected",
            "CIVVIS stopped",
            "JackOfAllTrades",
            "ForwardSettle",
            "HammerTime",
            "RunUpTheScore",
            "MoonshotFactory",
            "CultureShock",
            "LeapOfFaith",
            "SwingVote",
            "SiegeTheDay",
            "RomanHoliday’s AI Rework / RHAI",
            "Workshop updates are tested so existing saves keep loading cleanly",
            "optional desktop app",
            "HolyRoller",
            "TouristTrap",
            "ProdMaxxer",
            "without map flicker or opponent unit sounds",
            "First-game tip:",
            "step up toward King–Deity+2",
            "3, 5, 7 or 9 opponents",
            "Prince, no bonuses",
            "CQUI",
            "BBG (Gathering Storm)",
            "Tech/Civic Shuffle",
        ):
            self.assertIn(essential, options)
        modinfo = (rivals.SOURCE / rivals.MANIFEST).read_text(encoding="utf-8")
        self.assertIn("RomanHoliday's AI Rework / RHAI", modinfo)
        self.assertIn("For your first game", modinfo)
        bonus_sql = (rivals.SOURCE / "CivvisBonusOptions.sql").read_text(encoding="utf-8")
        self.assertIn("First game? Try Lv 4 (Prince) - No bonuses", bonus_sql)
        self.assertIn("CIVVIS beats Lv 8 Deity with zero AI bonuses", bonus_sql)
        self.assertIn("Recommended first game.", bonus_sql)
        self.assertIn("Pure CIVVIS strategy proven beating Lv 8 Deity with zero AI cheats", bonus_sql)
        self.assertTrue(bonus_sql.isascii(), "Keep CivvisBonusOptions.sql ASCII-safe for every Civ VI font")
        self.assertIn("RomanHoliday's AI Rework / RHAI", rivals.DESCRIPTION)
        self.assertIn("no modded units, civs, or balance changes", rivals.DESCRIPTION)
        self.assertIn("replaces the Single Player AI brain itself", rivals.DESCRIPTION)
        self.assertIn("proven beating Lv 8 Deity with zero AI bonuses", rivals.DESCRIPTION)
        self.assertIn("without map flicker or opponent unit sounds", rivals.DESCRIPTION)
        self.assertIn("great for your first game", rivals.DESCRIPTION)
        setup_sql = (rivals.SOURCE / "CivvisSetup.sql").read_text(encoding="utf-8")
        self.assertTrue(setup_sql.isascii(), "Keep CivvisSetup.sql ASCII-safe for every Civ VI font")
        self.assertIn("normal Civ VI rules (no modded units or balance changes)", setup_sql)
        self.assertIn("proven beating Lv 8 Deity with zero AI bonuses", setup_sql)
        report = (rivals.SOURCE / "CivvisReport.lua").read_text(encoding="utf-8")
        self.assertTrue(report.isascii(), "Keep CivvisReport.lua ASCII-safe for every Civ VI font")
        self.assertIn("Same adaptive planner as JackOfAllTrades; founds new cities wherever another city pays back its cost.", report)
        self.assertIn("Adaptive expansion playbook that founds new cities wherever they pay back their cost.", report)
        self.assertNotIn("Aggressive expansion playbook", report)
        self.assertEqual(report.count("Normal Civ VI rules; zero hidden cheats."), 2)
        self.assertIn("Open CIVVIS AI fix status, offline Your Elo, Victory pace, and all 9 strategy playbooks.", report)
        self.assertNotIn("follows a rival religion", report)
        self.assertNotIn("Claim contested land early with aggressive Settlers", report)
        player_elo = (rivals.SOURCE / "PlayerElo.lua").read_text(encoding="utf-8")
        self.assertTrue(player_elo.isascii(), "Keep PlayerElo.lua ASCII-safe for every Civ VI font")
        self.assertIn("Stays offline. Full breakdown: Reports (top-right) / Global / CIVVIS / Your Elo", player_elo)

    SETUP_TABLES = """
                CREATE TABLE Parameters(
                    ParameterId PRIMARY KEY, Name, Description, Domain, DefaultValue,
                    ConfigurationGroup, ConfigurationId, GroupId, SortIndex,
                    SupportsSinglePlayer DEFAULT 1, SupportsHotSeat DEFAULT 1,
                    SupportsLANMultiplayer DEFAULT 1, SupportsInternetMultiplayer DEFAULT 1,
                    SupportsPlayByCloud DEFAULT 1, Visible DEFAULT 1, ReadOnly DEFAULT 0);
                CREATE TABLE DomainValues(Domain, Value, Name, Description, SortIndex,
                    PRIMARY KEY(Domain, Value));
                CREATE TABLE ParameterDependencies(
                    ParameterId REFERENCES Parameters, ConfigurationGroup, ConfigurationId,
                    Operator, ConfigurationValue);
                INSERT INTO Parameters (ParameterId, Domain, DefaultValue, ConfigurationGroup,
                    ConfigurationId, GroupId, SortIndex)
                VALUES ('GameDifficulty', 'StandardDifficulties', 'DIFFICULTY_PRINCE', 'Game',
                    'GAME_HANDICAP', 'GameOptions', 50);
            """

    def test_choose_ai_is_a_basic_game_option_separate_from_difficulty(self):
        payload = rivals.files()
        mod = ET.fromstring(payload[rivals.MANIFEST])
        directions = mod.findtext("Properties/Description")
        teaser = mod.findtext("Properties/Teaser")
        self.assertRegex(directions, r"Single Player.*Create Game.*Choose AI")
        self.assertNotIn("\u2192", directions)  # Missing in the Mac game font.
        self.assertTrue(directions.isascii(), "Keep modinfo Description ASCII-safe for every Civ VI font")
        self.assertTrue(teaser.isascii(), "Keep modinfo Teaser ASCII-safe for every Civ VI font")
        for essential in ("not an LLM", "RHAI", "Quick Deals", "CIVVIS ready", "CIVVIS active"):
            self.assertIn(essential, directions)
        setup, = mod.findall("FrontEndActions/UpdateDatabase/File")
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(self.SETUP_TABLES)
            before = db.execute("SELECT * FROM Parameters").fetchone()
            db.executescript(payload[setup.text])
            self.assertEqual(db.execute("SELECT * FROM Parameters WHERE ParameterId='GameDifficulty'").fetchone(), before)
            choice, = db.execute("""
                SELECT ParameterId, Name, Domain, DefaultValue, SortIndex FROM Parameters
                WHERE ConfigurationId='CIVVIS_LINEUP' AND ConfigurationGroup='Game'
                  AND GroupId='BasicGameOptions' AND SupportsSinglePlayer AND SupportsHotSeat
                  AND NOT (SupportsLANMultiplayer OR SupportsInternetMultiplayer OR SupportsPlayByCloud)
            """)
            self.assertEqual(choice[:4], ("CivvisLineup", "Choose AI", "CivvisLineups", "site"))
            self.assertLess(choice[4], 50)
            checkbox, = db.execute("""
                SELECT Name, Domain, DefaultValue, SortIndex FROM Parameters
                WHERE ConfigurationId='CIVVIS_SHOW_STRATEGIES' AND ConfigurationGroup='Game'
                  AND GroupId='BasicGameOptions' AND SupportsSinglePlayer AND SupportsHotSeat
                  AND Visible AND NOT ReadOnly
            """)
            self.assertEqual(checkbox, ("Show CIVVIS strategies", "bool", 1, choice[4] + 1))
            self.assertEqual(list(db.execute("""
                SELECT ParameterId, Name, Domain, DefaultValue FROM Parameters
                WHERE ConfigurationId='CIVVIS_QUICK_TURNS' AND ConfigurationGroup='Game'
                  AND GroupId='GameOptions' AND Visible AND NOT ReadOnly
                  AND SupportsSinglePlayer AND NOT SupportsHotSeat
            """)), [("CivvisQuickTurns", "Faster CIVVIS turns", "bool", 0)])
            self.assertEqual(list(db.execute("""
                SELECT ParameterId, Name, Domain, DefaultValue FROM Parameters
                WHERE ConfigurationId='CIVVIS_LIVE_RULES' AND ConfigurationGroup='Game'
                  AND GroupId='GameOptions' AND Visible AND NOT ReadOnly
                  AND SupportsSinglePlayer AND NOT SupportsHotSeat
            """)), [("CivvisLiveRules", "CIVVIS competition tactics", "bool", 1)])
            self.assertEqual(list(db.execute("""
                SELECT ParameterId, Name, Domain, DefaultValue FROM Parameters
                WHERE ConfigurationId='CIVVIS_LAST_SEEN' AND ConfigurationGroup='Game'
                  AND GroupId='GameOptions' AND Visible AND NOT ReadOnly
                  AND SupportsSinglePlayer AND NOT SupportsHotSeat
                  AND NOT (SupportsLANMultiplayer OR SupportsInternetMultiplayer OR SupportsPlayByCloud)
            """)), [("CivvisLastSeen", "CIVVIS last sightings", "bool", 1)])
            self.assertEqual(list(db.execute("""
                SELECT ParameterId, Name, Domain, DefaultValue FROM Parameters
                WHERE ConfigurationId='CIVVIS_HIDE_HUD' AND ConfigurationGroup='Game'
                  AND GroupId='GameOptions' AND Visible AND NOT ReadOnly
                  AND SupportsSinglePlayer AND NOT SupportsHotSeat
                  AND NOT (SupportsLANMultiplayer OR SupportsInternetMultiplayer OR SupportsPlayByCloud)
            """)), [("CivvisHideHUD", "Hide HUD between turns", "bool", 0)])
            self.assertEqual(list(db.execute("""
                SELECT ParameterId, Name, Domain, DefaultValue FROM Parameters
                WHERE ConfigurationId='CIVVIS_ANIMATIONS' AND ConfigurationGroup='Game'
                  AND GroupId='GameOptions' AND Visible AND NOT ReadOnly
                  AND SupportsSinglePlayer AND NOT SupportsHotSeat
                  AND NOT (SupportsLANMultiplayer OR SupportsInternetMultiplayer OR SupportsPlayByCloud)
            """)), [("CivvisAnimations", "Opponent animations", "CivvisAnimations", "normal")])
            self.assertEqual(list(db.execute("""
                SELECT Value, Name FROM DomainValues WHERE Domain='CivvisAnimations' ORDER BY SortIndex
            """)), [("normal", "Normal"), ("fast", "Fast"), ("skip", "Skip")])
            for option in ("CivvisHideHUD", "CivvisAnimations"):
                for setting, value in (("WORLD_BUILDER", "1"), ("CIVVIS_LINEUP", "firaxis")):
                    self.assertTrue(db.execute("""
                        SELECT 1 FROM ParameterDependencies WHERE ParameterId=?
                          AND ConfigurationGroup='Game' AND ConfigurationId=? AND Operator='NotEquals'
                          AND CAST(ConfigurationValue AS TEXT)=?
                    """, (option, setting, value)).fetchone())
            for flag in ("SupportsLANMultiplayer", "SupportsInternetMultiplayer", "SupportsPlayByCloud"):
                self.assertEqual(list(db.execute(f"""
                    SELECT ConfigurationId, GroupId, DefaultValue FROM Parameters
                    WHERE ConfigurationId LIKE 'CIVVIS_%' AND {flag} ORDER BY SortIndex
                """)), [("CIVVIS_LINEUP", "GameOptions", "firaxis"), ("CIVVIS_BONUSES", "GameOptions", "difficulty")])
            modes = list(db.execute("SELECT Value, Name FROM DomainValues WHERE Domain=? ORDER BY SortIndex",
                                    (choice[2],)))
            self.assertEqual(modes[:4], [("site", "CIVVIS - civvis.ai lineup"),
                                        ("mixed", "CIVVIS - Mixed AI Strategies"),
                                        ("firaxis", "Firaxis (original AI)"), ("split", "CIVVIS + Firaxis")])
            # Check the picker against the source roster, including rows
            # without a victory contract and any future deployment agents.
            source = (rivals.DATA.parent / "src/strategies.rs").read_text(encoding="utf-8")
            rows = re.findall(r"PlayerStrategy \{([^{}]*)\}", source)
            deployed = dict(re.search(r'id: "(\w+)",\s+handle: "(\w+)"', row).groups()
                            for row in rows if "chassis: Chassis::Deployment" in row)
            # The mod does not offer the agents that play by name only.
            for name in re.findall(r'"(\w+)"', re.search(r"BY_NAME_ONLY: &\[&str\] = &\[([^\]]*)\]", source)[1]):
                del deployed[name]
            self.assertTrue(deployed)
            self.assertEqual(dict(modes[4:]), {"strong": "Strongest", **deployed})
            self.assertEqual(set(install.AI_FIX_LINEUPS), {"mixed", "strong", "site", *deployed})
            # Same order as the deployment roster at equal Elo.
            ratings = json.loads((rivals.DATA / "strategy_elo.json").read_text(encoding="utf-8"))["ratings"]
            expected = sorted(deployed, key=lambda k: -ratings.get(k, {}).get("elo", float("-inf")))
            self.assertEqual(rivals.site_ranks(), expected)
            self.assertIn("local siteRanks = " + install.lua_value(expected), payload["CivvisRivals.lua"])
            # A leader's votes hold for every computer player: only for all-CIVVIS games.
            votes, = [a for a in mod.findall("./InGameActions/UpdateDatabase") if a.findtext("File") == "CivvisVotes.sql"]
            rule, xp2, picked, opening, match, quick_deals = mod.findall("./ActionCriteria/Criteria")
            self.assertEqual(xp2.get("id"), "CivvisRivalsExpansion2")
            self.assertEqual(xp2.findtext("RuleSetInUse"), "RULESET_EXPANSION_2")
            self.assertEqual(quick_deals.get("id"), "CivvisQuickDealsActive")
            self.assertEqual(quick_deals.findtext("ModInUse"), install.QUICK_DEALS_MOD_ID)
            self.assertEqual((votes.get("criteria"), rule.get("any")), (rule.get("id"), "1"))
            self.assertEqual({tuple(x.text for x in match) for match in rule},
                             {("Game", "CIVVIS_LINEUP", mode) for mode, _ in modes if mode not in ("firaxis", "split")})
            # A desktop app that is already installed compares these two with exactly these
            # values (the check of version 21) and would refuse an item with one more.
            # A new choice gets a condition and files of its own, like `match` below.
            self.assertEqual({tuple(x.text for x in match) for match in picked},
                             {("Game", "CIVVIS_BONUSES", level)
                              for level in ("ai1", "ai2", "ai3", "fair4", "ai4", "ai5", "ai6", "ai7", "ai8", "lv9", "lv10",
                                            "lv5", "lv6", "lv7", "lv8")})
            self.assertEqual({tuple(x.text for x in match) for match in opening},
                             {("Game", "CIVVIS_BONUSES", level)
                              for level in ("ai1", "ai2", "ai3", "fair4", "ai4", "ai5", "ai6", "ai7", "ai8")})
            setup, = [a for a in mod.findall("./InGameActions/*") if a.get("criteria") == opening.get("id")]
            self.assertEqual(setup.findtext("File"), "CivvisOpening.sql")
            clones = mod.find("./InGameActions/UpdateDatabase[@id='CivvisBonusesModifiers']")
            self.assertGreater(int(setup.findtext("Properties/LoadOrder")), int(clones.findtext("Properties/LoadOrder")))
            self.assertEqual({a.findtext("File") for a in mod.findall("./InGameActions/*")
                              if a.get("criteria") == picked.get("id")}, {"CivvisBonuses.sql", "CivvisBonuses.lua"})
            # Match game difficulty loads the same three files, in the same order, so CIVVIS
            # seats on Prince receive zero AI bonuses while stock seats stay intact.
            self.assertEqual([tuple(x.text for x in m) for m in match], [("Game", "CIVVIS_BONUSES", "difficulty")])
            def loaded(*conditions):
                return [(a.tag, a.findtext("File"), a.findtext("Properties/LoadOrder"))
                        for a in mod.findall("./InGameActions/*") if a.get("criteria") in conditions]
            self.assertEqual(loaded(match.get("id")), [(tag, rivals.MATCH_FILES[name], order) for tag, name, order
                                                       in loaded(picked.get("id"), opening.get("id"))])
            for name, other in rivals.MATCH_FILES.items():
                self.assertEqual(payload[name], payload[other])
            level, = db.execute("""SELECT Domain, DefaultValue FROM Parameters WHERE ConfigurationId='CIVVIS_BONUSES'
                AND SupportsSinglePlayer AND SupportsHotSeat
                AND SupportsLANMultiplayer AND SupportsInternetMultiplayer AND SupportsPlayByCloud""")
            offered = dict(db.execute("SELECT Value, Name FROM DomainValues WHERE Domain=? ORDER BY SortIndex", level[:1]))
            self.assertEqual((level[1], list(offered)), ("difficulty", ["difficulty", *rivals.BONUS_LEVELS]))
            # The Mods screen must distinguish the default from the no-bonus
            # choice. The picker also has a second Prince option with bonuses.
            for label in (dict(modes)[choice[3]], offered[level[1]], offered["fair4"]):
                self.assertIn(label, directions)
            self.assertEqual(offered.pop("ai4"), "Prince with Firaxis bonuses")
            names = list(ai_bonuses.PICKER_NAMES)
            names[3] = "Lv 4 (Prince) - No bonuses"
            self.assertEqual(list(offered.values())[1:], names)
            self.assertIn(("CivvisBonuses", "Game", "GAME_START_ERA", "NotEquals", "ERA_FUTURE"),
                          list(db.execute("SELECT * FROM ParameterDependencies")))
            self.assertIn(("CivvisBonuses", "Game", "CIVVIS_LINEUP", "NotEquals", "firaxis"),
                          list(db.execute("SELECT * FROM ParameterDependencies")))
            self.assertIn(("CivvisOpenBook", "Game", "CIVVIS_LINEUP", "NotEquals", "firaxis"),
                          list(db.execute("SELECT * FROM ParameterDependencies")))
            # The tutorial and the scenarios show the same setup rows. Their opponents are not ours.
            self.assertEqual(list(db.execute("""
                SELECT ParameterId FROM Parameters WHERE ParameterId GLOB 'Civvis*' AND ParameterId NOT IN (
                    SELECT ParameterId FROM ParameterDependencies
                    WHERE ConfigurationId='RULESET' AND Operator='Exists'
                      AND ConfigurationValue='RULESET_STANDARD,RULESET_EXPANSION_1,RULESET_EXPANSION_2')""")), [])

    def test_bonus_check_reads_the_actual_package_before_replaying_sql(self):
        payload = rivals.bonuses()
        for standard in (False, True):
            with self.subTest(standard=standard), closing(sqlite3.connect(":memory:")) as db:
                db.executescript("""
                    CREATE TABLE Types(Type);
                    CREATE TABLE MajorStartingUnits(AiOnly, Era, District DEFAULT 'DISTRICT_CITY_CENTER');
                    CREATE TABLE GlobalParameters(Name, Value);
                    CREATE TABLE TraitModifiers(TraitType, ModifierId);
                    CREATE TABLE Modifiers(ModifierId PRIMARY KEY, ModifierType, RunOnce, Permanent,
                                           OwnerRequirementSetId, SubjectRequirementSetId);
                    CREATE TABLE ModifierArguments(ModifierId, Name, Type, Value TEXT, Extra, SecondExtra);
                    CREATE TABLE ModifierStrings(ModifierId, Context, Text);
                """)
                if not standard:
                    db.execute("INSERT INTO Types VALUES ('DISTRICT_GOVERNMENT')")
                for name, step in (("SCIENCE", 8), ("CULTURE", 8), ("FAITH", 8), ("GOLD", 20), ("PRODUCTION", 20),
                                   ("UNIT_XP", 10), ("COMBAT", 1), ("FREE_TECH_BOOSTS", 1), ("FREE_CIVIC_BOOSTS", 1)):
                    boost = name.startswith("FREE_")
                    key = "HIGH_DIFFICULTY_" + name + ("" if boost else "_SCALING")
                    db.execute("INSERT INTO Modifiers(ModifierId, OwnerRequirementSetId) VALUES (?, 'AI')", (key,))
                    db.execute("INSERT INTO ModifierArguments VALUES (?, 'Amount', 'LinearScaleFromDefaultHandicap', "
                               "?, ?, NULL)", (key, -1 if name == "COMBAT" else 0, step))
                    if name == "SCIENCE":
                        db.execute("INSERT INTO ModifierArguments VALUES (?, 'YieldType', 'ARGTYPE_IDENTITY', "
                                   "'YIELD_SCIENCE', NULL, NULL)", (key,))
                    if standard or not boost:
                        db.execute("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', ?)", (key,))
                check = verify._check_bonus_effects
                self.assertEqual(check(db, payload), {"bonus_database": "replayed in memory",
                                                      "bonus_effects": 243 if standard else 189,
                                                      "bonus_exact_opening": False})
                self.assertEqual(check(db, payload)["bonus_database"], "found in gameplay cache")
                # The exact opening has already detached the stock major AI effects.
                db.execute("DELETE FROM TraitModifiers")
                db.execute("INSERT INTO GlobalParameters VALUES ('CIVVIS_EXACT_OPENING','1')")
                db.executemany("INSERT INTO GlobalParameters VALUES (?,?)",
                               [("CIVVIS_OPENING_" + era, units[0]) for era, units in verify.START_ERAS.items()])
                # Non-City-Center AiOnly rows (e.g. RHAI Spaceport defenses) are left intact
                # by CivvisOpening.sql and must pass verification.
                db.execute("INSERT INTO MajorStartingUnits(AiOnly, Era, District) VALUES (1, 'ERA_ANCIENT', 'DISTRICT_SPACEPORT')")
                self.assertTrue(check(db, payload)["bonus_exact_opening"])
                key = "CIVVIS_HANDICAP_RAISE_4_TO_6_HIGH_DIFFICULTY_SCIENCE_SCALING"
                for damage, message in (
                    ("UPDATE ModifierArguments SET Value=56 WHERE ModifierId=? AND Name='Amount'",
                     "fixed amount of 16"),
                    ("UPDATE ModifierArguments SET Value='YIELD_CULTURE' WHERE ModifierId=? AND Name='YieldType'",
                     "changes the stock effect"),
                    ("UPDATE ModifierArguments SET Type='LinearScaleFromDefaultHandicap' WHERE ModifierId=?", "fixed"),
                    ("DELETE FROM Modifiers WHERE ModifierId=?", "Missing CIVVIS bonus effect"),
                    ("DELETE FROM ModifierArguments WHERE ModifierId=?", "Incorrect CIVVIS bonus effect"),
                    ("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', ?)", "shared trait"),
                    ("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', "
                     "'HIGH_DIFFICULTY_SCIENCE_SCALING')", "stock AI effects"),
                    ("INSERT INTO MajorStartingUnits(AiOnly, Era) VALUES (1,'ERA_ANCIENT')", "stock AI starting units"),
                    ("INSERT INTO MajorStartingUnits(AiOnly, Era) VALUES (1,'ERA_ATOMIC')", "stock AI starting units"),
                    ("DELETE FROM GlobalParameters WHERE Name='CIVVIS_OPENING_ERA_MODERN'", "ERA_MODERN"),
                ):
                    with self.subTest(damage=damage):
                        db.execute("SAVEPOINT mutation")
                        db.execute(damage, (key,) if "?" in damage else ())
                        with self.assertRaisesRegex(ValueError, message):
                            check(db, payload)
                        db.execute("ROLLBACK TO mutation")
                        db.execute("RELEASE mutation")
                # Balance mods flattening a bonus to ARGTYPE_IDENTITY (Value='0') pass verification.
                db.execute("DELETE FROM Modifiers WHERE ModifierId GLOB 'CIVVIS_HANDICAP_*'")
                db.execute("DELETE FROM ModifierArguments WHERE ModifierId GLOB 'CIVVIS_HANDICAP_*'")
                db.execute("DELETE FROM ModifierStrings WHERE ModifierId GLOB 'CIVVIS_HANDICAP_*'")
                db.execute("DELETE FROM GlobalParameters")
                db.execute("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', 'HIGH_DIFFICULTY_COMBAT_SCALING')")
                for name in ("SCIENCE", "CULTURE", "FAITH", "GOLD", "PRODUCTION", "UNIT_XP"):
                    db.execute("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', ?)",
                               (f"HIGH_DIFFICULTY_{name}_SCALING",))
                if standard:
                    for name in ("FREE_TECH_BOOSTS", "FREE_CIVIC_BOOSTS"):
                        db.execute("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', ?)",
                                   (f"HIGH_DIFFICULTY_{name}",))
                db.execute("UPDATE ModifierArguments SET Type='ARGTYPE_IDENTITY', Value='0', Extra=NULL "
                           "WHERE ModifierId='HIGH_DIFFICULTY_COMBAT_SCALING' AND Name='Amount'")
                self.assertEqual(check(db, payload)["bonus_database"], "replayed in memory")

    def test_exact_opening_moves_only_complete_stock_packages(self):
        script = rivals.files()["CivvisOpening.sql"]
        for scenario in ("standard", "expansion", "other_district", "custom_start", "custom_effect", "custom_tile", "extra_ai",
                         "wrong_unit", "missing_era"):
            with self.subTest(scenario=scenario), closing(sqlite3.connect(":memory:")) as db:
                db.executescript("""
                    CREATE TABLE MajorStartingUnits(Unit, Era, District, Quantity, NotStartTile, OnDistrictCreated,
                        AiOnly, MinDifficulty, DifficultyDelta);
                    CREATE TABLE TraitModifiers(TraitType, ModifierId);
                    CREATE TABLE Modifiers(ModifierId);
                    CREATE TABLE GlobalParameters(Name PRIMARY KEY, Value);
                    INSERT INTO MajorStartingUnits VALUES
                        ('UNIT_WARRIOR','ERA_ANCIENT','DISTRICT_CITY_CENTER',1,1,0,0,NULL,0),
                        ('UNIT_SETTLER','ERA_FUTURE','DISTRICT_CITY_CENTER',1,0,1,1,'DIFFICULTY_EMPEROR',0.5),
                        ('UNIT_WARRIOR','ERA_ANCIENT','DISTRICT_CITY_CENTER',1,1,0,1,'DIFFICULTY_KING',1),
                        ('UNIT_SETTLER','ERA_ANCIENT','DISTRICT_CITY_CENTER',1,0,1,1,'DIFFICULTY_EMPEROR',0.5),
                        ('UNIT_BUILDER','ERA_ANCIENT','DISTRICT_CITY_CENTER',1,0,1,1,'DIFFICULTY_KING',0.5);
                    INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV','LOW_DIFFICULTY_COMBAT_SCALING'),
                        ('TRAIT_LEADER_MINOR_CIV','HIGH_DIFFICULTY_COMBAT_SCALING');
                """)
                openings = {era: units[-1 if scenario == "expansion" else 0]
                            for era, units in verify.START_ERAS.items()}
                for era, unit in openings.items():
                    if era != "ERA_ANCIENT":
                        db.execute("""INSERT INTO MajorStartingUnits
                            SELECT CASE WHEN Unit='UNIT_WARRIOR' THEN ? ELSE Unit END, ?, District, Quantity,
                                   NotStartTile, OnDistrictCreated, AiOnly, MinDifficulty, DifficultyDelta
                            FROM MajorStartingUnits WHERE Era='ERA_ANCIENT' AND AiOnly=1""", (unit, era))
                if scenario == "wrong_unit":
                    db.execute("UPDATE MajorStartingUnits SET Unit='UNIT_SCOUT' WHERE Unit='UNIT_RANGER'")
                if scenario == "missing_era":
                    db.execute("DELETE FROM MajorStartingUnits WHERE Era='ERA_INFORMATION'")
                names = [f"{key}_SCALING" for key in ("SCIENCE", "CULTURE", "FAITH", "GOLD", "PRODUCTION",
                                                      "UNIT_XP", "COMBAT")]
                if scenario == "standard":
                    names.extend(["FREE_TECH_BOOSTS", "FREE_CIVIC_BOOSTS"])
                if scenario == "custom_effect":
                    names.pop()
                if scenario == "custom_start":
                    db.execute("UPDATE MajorStartingUnits SET DifficultyDelta=1 WHERE Unit='UNIT_BUILDER'")
                if scenario == "custom_tile":
                    db.execute("UPDATE MajorStartingUnits SET NotStartTile=0 WHERE Unit='UNIT_WARRIOR'")
                if scenario == "extra_ai":
                    db.execute("INSERT INTO MajorStartingUnits SELECT * FROM MajorStartingUnits "
                               "WHERE Unit='UNIT_BUILDER'")
                if scenario == "other_district":
                    db.execute("INSERT INTO MajorStartingUnits VALUES "
                               "('UNIT_INFANTRY','ERA_ANCIENT','DISTRICT_SPACEPORT',2,0,1,1,'DIFFICULTY_KING',1)")
                starts = list(db.execute("SELECT * FROM MajorStartingUnits"))
                for name in names:
                    stock = "HIGH_DIFFICULTY_" + name
                    db.execute("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', ?)", (stock,))
                    db.execute("INSERT INTO Modifiers VALUES (?)", ("CIVVIS_HANDICAP_0_" + stock,))
                db.executescript(script)
                active = scenario in ("standard", "expansion", "other_district")
                expected = {"CIVVIS_OPENING_" + era: unit for era, unit in openings.items()}
                expected["CIVVIS_EXACT_OPENING"] = "1"
                self.assertEqual(dict(db.execute("SELECT Name, Value FROM GlobalParameters")), expected if active else {})
                self.assertEqual(list(db.execute("SELECT * FROM MajorStartingUnits")),
                                 starts[:2] + starts[-1:] * (scenario == "other_district") if active else starts)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM TraitModifiers").fetchone(),
                                 (2,) if active else (2 + len(names),))
                self.assertEqual(db.execute("SELECT COUNT(*) FROM TraitModifiers WHERE TraitType='TRAIT_LEADER_MINOR_CIV'"
                                            ).fetchone(), (1,))

    def test_private_item_is_self_contained_and_rebuildable(self):
        self.cli("vdf", self.stage, "--item", 123, "--note", 'Version "A"')
        vdf = (self.stage / "workshop_item.vdf").read_text(encoding="utf-8")
        self.assertIn('"title"\t\t"CIVVIS AI fix"', vdf)
        self.assertIn('"visibility"\t"2"', vdf)
        self.assertIn('"publishedfileid"\t"123"', vdf)
        self.assertIn('Version \\"A\\"', vdf)
        self.assertNotRegex(vdf, r"(?i)github|civvis\.app|requires the app")
        preview = self.stage / "preview.jpg"
        self.assertIn(str(preview.resolve()).replace("\\", "\\\\"), vdf)
        self.assertTrue(preview.read_bytes().startswith(b"\xff\xd8"))
        self.assertLess(preview.stat().st_size, 1024 * 1024)
        before = verify.verify(self.content)
        self.cli("build", self.content)
        self.assertEqual(before, verify.verify(self.content))
        with self.assertRaises(ValueError):
            self.cli("build", self.content, "--companion")
        self.assertEqual(before, verify.verify(self.content))

    def test_public_update_requires_the_existing_item_and_standalone_package(self):
        ident = "3859997201"
        destination = self.stage / "workshop_item.vdf"
        for args in (["--public-beta"], ["--item", ident], ["--item", "0" + ident],
                     ["--item", ident, "--public-beta", "--companion"],
                     ["--item", "123", "--public-beta"], ["--item", str(2**64 + int(ident))]):
            with self.subTest(args=args), redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                self.cli("vdf", self.stage, *args)
            self.assertFalse(self.stage.exists())
        self.cli("vdf", self.stage, "--item", ident, "--public-beta")
        public = destination.read_text(encoding="utf-8")
        self.assertIn(f'"publishedfileid"\t"{ident}"', public)
        self.assertIn('"visibility"\t"0"', public)
        self.assertIn("Public beta", public)
        self.assertIn("Subscribe", public)
        self.assertNotIn('"previewfile"', public)
        self.assertEqual(public, workshop.vdf(self.content, ident, public_beta=True))
        with self.assertRaises(ValueError):
            workshop.vdf(self.content, ident)
        self.cli("vdf", self.stage, "--item", ident, "--public-beta",
                 "--preview", rivals.SOURCE / "preview.jpg")
        self.assertIn('"previewfile"', destination.read_text(encoding="utf-8"))

    def test_never_sweep_unrelated_files_into_the_item_or_remove_them(self):
        self.content.mkdir(parents=True)
        other = self.content / "config.json"
        other.write_text("private", encoding="utf-8")
        for method in (rivals.build, verify.verify):
            with self.assertRaises(ValueError):
                method(self.content)
        self.assertEqual(other.read_text(encoding="utf-8"), "private")
        other.unlink()
        self.cli("build", self.content)
        (self.content / "CivvisRivals.lua").write_text("", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "CivvisRivals.lua"):
            verify.verify(self.content)

    def test_companion_is_still_an_explicit_separate_item(self):
        self.cli("vdf", self.stage, "--companion")
        self.assertTrue(workshop._is_ours(self.content))
        self.assertFalse((self.content / rivals.MANIFEST).exists())
        with self.assertRaises(ValueError):
            rivals.build(self.content)

    def test_openings_and_windows_come_from_the_measured_tables(self):
        tables, windows = rivals.ratings(), rivals.windows()
        self.assertEqual(list(tables), list(rivals.TABLES))
        self.assertEqual(list(windows), list(rivals.TABLES))
        for setup, elo in tables.items():
            self.assertEqual(set(elo), set(rivals.SPECIALISTS))
            self.assertLessEqual(set(windows[setup]), set(rivals.OUTCOMES.values()))
            for value in windows[setup].values():
                self.assertGreaterEqual(value["games"], 30)
                self.assertLessEqual(value["early"], value["late"])
        # Rating the agents again must not move what subscribers play.
        self.assertEqual(tables["continents6"]["holy"], 1981)
        self.assertEqual(windows["continents6"]["holy"], {"early": 154, "late": 182, "games": 200})
        script = rivals.files()["CivvisRivals.lua"]
        self.assertIn(install.lua_value(tables), script)
        self.assertIn(install.lua_value(windows), script)

    def log_fixture(self):
        self.content = self.stage / "steamapps" / "workshop" / "content" / "289070" / "12345"
        self.cli("build", self.content)
        self.modding = self.stage / "Modding.log"
        self.core = self.stage / "GameCore.log"
        self.ai = self.stage / "AI_Victories.csv"
        self.path = str(self.content / rivals.MANIFEST)
        self.mod = "\n".join(("[101.2] Subscription Service - Detected 1 subscriptions",
                             f"[101.2] Loading Mod - {self.path}",
                             "ModdingUpdateConfigurationDatabase - Loading CivvisSetup.sql",
                             "Target in-game actions (in order of application):", rivals.MOD_ID.upper(),
                             "Modding Framework - Applying Components",
                             "Applying Component - CivvisRivalsStrategies (UpdateDatabase)",
                             "UpdateDatabase - Loading CivvisPriorities.sql",
                             "UpdateDatabase - Loading CivvisVotes.sql",
                             "Applying Component - CivvisRivalsAI (AddGameplayScripts)",
                             "Applying Component - CivvisRivalsReport (AddUserInterfaces)",
                             "Modding Framework - Finished Apply Components"))
        self.modding.write_text(self.mod, encoding="utf-8-sig")
        self.players = """Current Civ/Leader State:
[110.1] Player 0: Civilization - (null) (0), - Level - CIVILIZATION_LEVEL_FULL_CIV, SlotStatus - AI
[110.1] Initializing player from config:
[110.1] Player 0: Civilization - A, - Level - CIVILIZATION_LEVEL_FULL_CIV, SlotStatus - Human
[110.1] Player 1: Civilization - B, - Level - CIVILIZATION_LEVEL_FULL_CIV, SlotStatus - AI
[110.1] Player 2: Civilization - C, - Level - CIVILIZATION_LEVEL_CITY_STATE, SlotStatus - AI
[110.1] Player 62: Civilization - D, - Level - CIVILIZATION_LEVEL_FREE_CITIES, SlotStatus - AI
[110.1] Player 63: Civilization - E, - Level - CIVILIZATION_LEVEL_TRIBE, SlotStatus - AI
"""
        self.core.write_text(self.players, encoding="utf-8")
        self.header = ("Game Turn, Player, Strategy, Status\n"
                       "1, 1, CIVVIS_CAMPUS, Forbidden\n1, 0, STRATEGY_NAVAL, Following\n")
        self.record = "8, 1, CIVVIS_CAMPUS, Following\n"
        self.ai.write_text(self.header + self.record, encoding="utf-8-sig")

    def test_autoplay_must_have_used_the_build_being_verified(self):
        self.log_fixture()
        self.modding.write_text(self.mod + "\nApplying Component - CivvisControlAgentUI (AddUserInterfaces)")
        log = self.stage / "Automation.log"
        actual = (self.content / "CivvisRivals.lua").read_text().split('"')[1]

        def receipt(build, **settings):
            event = dict(kind="autoplay", ai_fix_build=build, **settings)
            return "CIVVISJSON " + json.dumps(event) + "\n"

        # A workshop download can take precedence over a different staged
        # package with the same mod ID. Both can use the same strategy names.
        wrong = "000000000000"
        log.write_text(receipt(actual) + receipt(wrong))
        with self.assertRaisesRegex(ValueError, f"Autoplay.*{wrong}.*{actual}"):
            verify.verify(self.content, logs=self.stage)
        log.write_text(receipt(wrong) + "unrelated line\n" + receipt(actual))
        self.assertEqual(verify.verify(self.content, logs=self.stage)["autoplay_build"], actual)

        # A separate trial copy reports its own stamp. A manual launch can
        # also leave an earlier controller log on disk.
        log.write_text(receipt(wrong, ai_fix_trial=True))
        self.assertNotIn("autoplay_build", verify.verify(self.content, logs=self.stage))
        log.write_text(receipt(wrong))
        os.utime(log, (1, 1))
        self.assertNotIn("autoplay_build", verify.verify(self.content, logs=self.stage))
        log.write_text(receipt(wrong))
        self.modding.write_text(self.mod)
        self.assertNotIn("autoplay_build", verify.verify(self.content, logs=self.stage))

    def test_check_the_bonus_components_against_the_last_configured_game(self):
        self.log_fixture()
        config = self.stage / "GameCoreAppConfig.log"
        def choice(key):
            return json.dumps({"GAME_ROOT": {"value": {"CIVVIS_BONUSES": {"value": key}}}, "PLAYER_1": {}})

        config.write_text(choice("difficulty") + "\n" + choice("ai2"))
        with self.assertRaisesRegex(ValueError, "CivvisBonuses.sql"):
            verify.verify(self.content, logs=self.stage)
        components = ("UpdateDatabase - Loading CivvisBonuses.sql\n"
                      "Applying Component - CivvisBonusesScript (AddGameplayScripts)\n")
        self.modding.write_text(self.mod + "\n" + components)
        with self.assertRaisesRegex(ValueError, "CivvisOpening.sql"):
            verify.verify(self.content, logs=self.stage)
        self.modding.write_text(self.mod + "\n" + components + "UpdateDatabase - Loading CivvisOpening.sql")
        self.assertEqual(verify.verify(self.content, logs=self.stage)["bonus_choice"], "ai2")
        cache = {"bonus_database": "replayed in memory", "bonus_exact_opening": False}
        with patch.object(verify, "_check_cache", return_value=cache):
            with self.assertRaisesRegex(ValueError, "absent from the gameplay cache"):
                verify.verify(self.content, cache=self.stage, logs=self.stage)
            cache["bonus_database"] = "found in gameplay cache"
            with self.assertRaisesRegex(ValueError, "exact opening"):
                verify.verify(self.content, cache=self.stage, logs=self.stage)
            cache["bonus_exact_opening"] = True
            self.assertTrue(verify.verify(self.content, cache=self.stage, logs=self.stage)["bonus_exact_opening"])

        config.write_text(choice("difficulty"))
        with self.assertRaisesRegex(ValueError, "CivvisBonuses.sql"):
            verify.verify(self.content, logs=self.stage)
        match = ("UpdateDatabase - Loading CivvisBonusesMatch.sql\n"
                 "Applying Component - CivvisBonusesScriptMatch (AddGameplayScripts)\n"
                 "UpdateDatabase - Loading CivvisOpeningMatch.sql")
        self.modding.write_text(self.mod + "\n" + match)
        self.assertEqual(verify.verify(self.content, logs=self.stage)["bonus_choice"], "difficulty")
        self.modding.write_text(self.mod)
        with self.assertRaisesRegex(ValueError, "CivvisBonusesMatch.sql"):
            verify.verify(self.content, logs=self.stage)
        self.modding.write_text(self.mod + "\n" + components + "UpdateDatabase - Loading CivvisOpening.sql")

        for fragment in (None, {}, {"value": {}}, {"value": None}):
            config.write_text(choice("ai2") + "\n" + json.dumps({"PLAYER_1": {}, "GAME_ROOT": fragment}))
            self.assertEqual(verify._resolved_setup(self.stage), (None, "ai2"))
        # A later resolved game with a hidden picker supersedes the earlier one.
        config.write_text(choice("ai2") + "\n" + json.dumps({"PLAYER_1": {}, "GAME_HANDICAP": {"value": 1}}))
        self.assertEqual(verify._resolved_setup(self.stage), (None, None))
        config.write_text(choice("ai0"))
        with self.assertRaisesRegex(ValueError, "Unknown CIVVIS bonus"):
            verify.verify(self.content, logs=self.stage)

    def test_control_must_have_chosen_the_cached_defaults_in_this_game(self):
        self.log_fixture()
        payload = rivals.files()
        cache = self.stage / "DebugConfiguration.sqlite"
        with closing(sqlite3.connect(cache)) as db:
            db.executescript(self.SETUP_TABLES + payload["CivvisSetup.sql"])
            db.executescript("""
                UPDATE Parameters SET DefaultValue='siege' WHERE ConfigurationId='CIVVIS_LINEUP';
                UPDATE Parameters SET DefaultValue='ai2' WHERE ConfigurationId='CIVVIS_BONUSES';
            """)
        with closing(sqlite3.connect(self.stage / "DebugGameplay.sqlite")) as db:
            db.executescript(NativeLists.TABLES)
            NativeLists.seed_items(db, [priorities.PREFIXES[system] + item
                                        for groups in priorities.PRIORITIES.values()
                                        for system, entries in groups.items() for item in entries])
            db.executescript(payload["CivvisPriorities.sql"])
        config = self.stage / "GameCoreAppConfig.log"
        game = {"CIVVIS_BONUSES": {"value": "ai2"}, "CIVVIS_LINEUP": {"value": "siege"}}
        resolved = json.dumps({"PLAYER_1": {}, "GAME_ROOT": {"value": game}})
        config.write_text(resolved)
        control = "Applying Component - CivvisControlAgentUI (AddUserInterfaces)"
        bench = "ModdingUpdateConfigurationDatabase - Loading CivvisBenchBonuses.sql"
        rebuild = "Rebuilding configuration database."
        components = ("UpdateDatabase - Loading CivvisBonuses.sql\n"
                      "Applying Component - CivvisBonusesScript (AddGameplayScripts)\n"
                      "UpdateDatabase - Loading CivvisOpening.sql\n" + control)
        current = rebuild + "\n" + self.mod.replace("Target in-game actions", bench + "\nTarget in-game actions")
        current = current.replace("Modding Framework - Finished", components + "\nModding Framework - Finished")
        self.modding.write_text(current)
        with patch.object(verify, "_check_bonus_effects", return_value={
                "bonus_database": "found in gameplay cache", "bonus_exact_opening": True}):
            checked = verify.verify(self.content, cache=self.stage, logs=self.stage)
            self.assertEqual(checked["bench_setup"], {"lineup": "siege", "bonuses": "ai2"})
            with self.assertRaisesRegex(ValueError, "Hot Seat defaults"):
                verify.verify(self.content, cache=self.stage)
            for stale in (current.replace(control, ""), current.replace(bench, ""),
                          current.replace(rebuild, ""), current.replace("Loading CivvisSetup.sql", ""),
                          current.replace(bench, bench + "\n" + rebuild),
                          current + "\n" + current.replace(bench, "").replace(rebuild, "")):
                self.modding.write_text(stale)
                with self.assertRaisesRegex(ValueError, "Hot Seat defaults"):
                    verify.verify(self.content, cache=self.stage, logs=self.stage)
            self.modding.write_text(current)
            for mode, error in ((None, "test settings"), ("unknown", "test settings"),
                                ("split", "test settings"), ("mixed", "Hot Seat defaults")):
                config.write_text(resolved + "\n" + json.dumps({
                    "PLAYER_1": {}, "CIVVIS_BONUSES": game["CIVVIS_BONUSES"], "CIVVIS_LINEUP": {"value": mode}}))
                with self.assertRaisesRegex(ValueError, error):
                    verify.verify(self.content, cache=self.stage, logs=self.stage)
            config.write_text(resolved)
            with closing(sqlite3.connect(cache)) as db:
                db.executescript("UPDATE Parameters SET DefaultValue=0 WHERE ParameterId='CivvisShowStrategies'")
            with self.assertRaisesRegex(ValueError, "checked by default"):
                verify.verify(self.content, cache=self.stage, logs=self.stage)
            with closing(sqlite3.connect(cache)) as db:
                db.executescript("UPDATE Parameters SET DefaultValue=1 WHERE ParameterId='CivvisShowStrategies'")
                db.executescript("UPDATE Parameters SET DefaultValue=1 WHERE ParameterId='CivvisQuickTurns'")
            with self.assertRaisesRegex(ValueError, "Faster CIVVIS turns"):
                verify.verify(self.content, cache=self.stage, logs=self.stage)
            with closing(sqlite3.connect(cache)) as db:
                db.executescript("UPDATE Parameters SET DefaultValue=0 WHERE ParameterId='CivvisQuickTurns'")
                db.executescript("UPDATE Parameters SET DefaultValue=0 WHERE ParameterId='CivvisLiveRules'")
            with self.assertRaisesRegex(ValueError, "CIVVIS competition tactics"):
                verify.verify(self.content, cache=self.stage, logs=self.stage)
            with closing(sqlite3.connect(cache)) as db:
                db.executescript("UPDATE Parameters SET DefaultValue=1 WHERE ParameterId='CivvisLiveRules'")
                db.executescript("UPDATE Parameters SET DefaultValue=1 WHERE ParameterId='CivvisHideHUD'")
            with self.assertRaisesRegex(ValueError, "Hide HUD between turns"):
                verify.verify(self.content, cache=self.stage, logs=self.stage)
            with closing(sqlite3.connect(cache)) as db:
                db.executescript("UPDATE Parameters SET DefaultValue=0 WHERE ParameterId='CivvisHideHUD'")
                db.executescript("UPDATE Parameters SET DefaultValue='ai1' WHERE ConfigurationId='CIVVIS_BONUSES'")
            with self.assertRaisesRegex(ValueError, "bonuses default"):
                verify.verify(self.content, cache=self.stage, logs=self.stage)

    def test_engine_strategy_requires_the_companion_components(self):
        self.log_fixture()
        record = self.record.replace("CIVVIS_CAMPUS", "CIVVIS_ENGINE_SEAT")
        self.ai.write_text(self.header + record, encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "Engine strategy logged without"):
            verify.verify(self.content, logs=self.stage)
        self.modding.write_text(self.mod + "\nUpdateDatabase - Loading CivvisSolo.sql\n"
                                "Applying Component - CivvisSoloTurns (AddGameplayScripts)\n"
                                "Applying Component - CivvisSoloSeats (AddUserInterfaces)\n")
        result = verify.verify(self.content, logs=self.stage)
        self.assertEqual(result["engine_seats"], [1])
        self.assertEqual(result["native_following"], [(1, "CIVVIS_ENGINE_SEAT")])
        with self.assertRaisesRegex(ValueError, "Firaxis seat"):
            verify.verify(self.content, logs=self.stage, expect_ai="firaxis")

    def test_dry_run_requires_real_following_log_for_live_evidence(self):
        self.log_fixture()
        self.ai.write_text(self.header, encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "No native AI"):
            verify.verify(self.content, logs=self.stage)
        self.ai.write_text(self.header + self.record, encoding="utf-8")
        self.assertEqual(verify.verify(self.content, logs=self.stage)["native_following"], [(1, "CIVVIS_CAMPUS")])
        for failure in ("could not plan 2 test", "could not direct cities 2 test", "could not go to war 2 test",
                        "Runtime Error CivvisBonuses.lua", "Runtime Error CivvisSoloBody.lua"):
            (self.stage / "Lua.log").write_text(f"CIVVIS AI fix {failure}", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "AI fix error"):
                verify.verify(self.content, logs=self.stage)
        self.modding.write_text(self.mod.replace("Applying Component -", "*"), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "Applying Component"):
            verify.verify(self.content, logs=self.stage)

    def test_following_is_required_for_computer_majors_only(self):
        self.log_fixture()
        for slot in (0, 2, 62, 63, 99):
            with self.subTest(slot=slot), self.assertRaisesRegex(ValueError, f"Seat {slot}"):
                self.ai.write_text(self.header + self.record + f"8, {slot}, CIVVIS_FOUND, Following\n",
                                   encoding="utf-8")
                verify.subscription(self.stage)
        self.ai.write_text(self.header + self.record, encoding="utf-8")
        self.core.write_text(self.players.replace("SlotStatus - Human", "SlotStatus - AI"), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "computer seats"):
            verify.subscription(self.stage)
        self.ai.write_text(self.header + self.record + "9, 0, CIVVIS_FOUND, Following\n", encoding="utf-8")
        self.assertEqual(verify.subscription(self.stage)["native_seats"], [0, 1])

    def leaders_vote(self, on):
        line = "UpdateDatabase - Loading CivvisVotes.sql\n"
        self.modding.write_text(self.mod if on else self.mod.replace(line, ""), encoding="utf-8")

    def test_leaders_votes_load_for_civvis_opponents_only(self):
        self.log_fixture()
        verify.subscription(self.stage)
        self.leaders_vote(False)
        with self.assertRaisesRegex(ValueError, "no CivvisVotes"):
            verify.subscription(self.stage)

    def test_combined_ai_requires_the_right_computers_on_both_sides(self):
        self.log_fixture()
        with self.assertRaisesRegex(ValueError, "two computer"):
            verify.subscription(self.stage, expect_ai="split")
        self.core.write_text(self.players + "".join(
            f"Player {i}: Civilization - F, - Level - CIVILIZATION_LEVEL_FULL_CIV, SlotStatus - AI\n"
            for i in (7, 4)), encoding="utf-8")
        civvis = self.header + self.record + "8, 7, CIVVIS_FOUND, Following\n"
        self.ai.write_text(civvis, encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "Firaxis.*4"):
            verify.subscription(self.stage, expect_ai="split")
        both = civvis + "8, 4, STRATEGY_EARLY_EXPLORATION, Following\n"
        self.ai.write_text(both, encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "votes of original Firaxis"):
            verify.subscription(self.stage, expect_ai="split")
        self.leaders_vote(False)
        self.cli("check-subscription", "--item", "12345", "--logs", self.stage, "--expect-ai", "split")
        self.assertEqual(verify.subscription(self.stage, expect_ai="split")["firaxis_seats"], [4])
        with self.assertRaisesRegex(ValueError, "computer seats"):
            verify.subscription(self.stage)  # default remains strict
        self.ai.write_text(both + "9, 4, CIVVIS_FOUND, Following\n", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "unexpected.*4"):
            verify.subscription(self.stage, expect_ai="split")

    def test_original_ai_needs_positive_stock_records_and_no_civvis_activations(self):
        self.log_fixture()
        with self.assertRaisesRegex(ValueError, "unexpected.*1"):
            verify.subscription(self.stage, expect_ai="firaxis")
        self.ai.write_text(self.header, encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "Firaxis.*1"):
            verify.subscription(self.stage, expect_ai="firaxis")
        self.ai.write_text(self.header + "5, 1, STRATEGY_RAPID_EXPANSION, Following\n", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "votes of original Firaxis"):
            verify.subscription(self.stage, expect_ai="firaxis")
        self.leaders_vote(False)
        self.cli("verify", self.content, "--logs", self.stage, "--expect-ai", "firaxis")
        receipt = verify.subscription(self.stage, expect_ai="firaxis")
        self.assertEqual(receipt["native_following"], [])
        self.assertEqual(receipt["firaxis_seats"], [1])
        with self.assertRaisesRegex(ValueError, "No native AI"):
            verify.subscription(self.stage)

    def test_subscription_is_read_from_the_item_civ_vi_actually_loaded(self):
        self.log_fixture()
        with patch.object(workshop.env, "logs_dir", return_value=self.stage), \
             patch.object(workshop, "publish", side_effect=AssertionError), \
             redirect_stdout(io.StringIO()) as out:
            self.assertEqual(workshop.main(["check-subscription", "--item", "12345"]), 0)
        receipt = json.loads(out.getvalue())
        self.assertEqual(receipt["workshop_item"], "12345")
        self.assertEqual(receipt["native_seats"], [1])
        self.assertEqual(receipt["payload_sha256"], verify.verify(self.content)["payload_sha256"])
        # Steam's Windows path separators as well as the Mac form.
        self.modding.write_text(self.mod.replace("/", "\\"), encoding="utf-8")
        self.cli("check-subscription", "--logs", self.stage)
        with redirect_stderr(io.StringIO()) as err:
            self.assertEqual(workshop.main(["check-subscription", "--item", "9", "--logs", str(self.stage)]), 1)
        self.assertIn("expected 9", err.getvalue())
        (self.content / "CivvisRivals.lua").write_text("-- outdated", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "differs"):
            verify.subscription(self.stage)

    def test_the_engines_seats_sleep_without_the_app(self):
        payload = rivals.files()
        engine = {name: payload[name] for name in solo.payload()}
        self.assertEqual(engine, solo.payload(), "the item carries exactly what the app's own mod does")
        for name, text in engine.items():
            with self.subTest(file=name):
                # Nothing but the database the app leaves at its one place on each system.
                self.assertEqual(set(re.findall(r'"([^"]*\.sqlite)"', text)) - set(solo.SETTINGS.values()), set())
                self.assertNotRegex(text, r"(?i)github|https?://|\bio\.|loadfile\(|dofile\(")
                if name.endswith(".lua"):
                    self.assertLessEqual(len(text.encode("utf-8")), install.LUA_SIZE_KNOWN_GOOD)
        for seat in solo.SEATS:
            # The agent is not even read unless the app is alive as the game loads.
            text = engine[f"{install.SOLO_AGENT.format(seat=seat)}.lua"]
            self.assertLess(text.index(f"CivvisSoloLive() and CivvisSoloSeated({seat}) then"),
                            text.index(f'include("{solo.BODY}")'))
            self.assertEqual(text.count("include("), 1)
        trial = rivals.trial_files()
        self.assertFalse([name for name in trial if "Solo" in name])
        self.assertNotIn("Solo", "".join(trial.values()), "two mods would each open every turn")

    def test_in_place_upgrade_needs_a_new_subscriber_session(self):
        self.log_fixture()
        logs = (self.modding, self.core, self.ai)
        latest = max(p.stat().st_mtime for p in logs) + 60
        # Even a one-file update can keep the same folder, GUID and opening.
        for path in self.content.iterdir():
            with self.subTest(file=path.name):
                original = path.stat()
                os.utime(path, (latest, latest))
                with self.assertRaisesRegex(ValueError, "predates the Workshop update"):
                    verify.subscription(self.stage)
                os.utime(path, ns=(original.st_atime_ns, original.st_mtime_ns))
        for log in logs:
            os.utime(log, (latest, latest))
        for log in logs:
            with self.subTest(log=log.name):
                os.utime(log, (1, 1))
                with self.assertRaisesRegex(ValueError, log.name + " predates"):
                    verify.subscription(self.stage)
                os.utime(log, (latest, latest))
        # A verifier can still inspect historical logs against a local build.
        script = self.content / "CivvisRivals.lua"
        os.utime(script, (latest + 60, latest + 60))
        self.assertEqual(verify.verify(self.content, logs=self.stage)["native_seats"], [1])
        for log in logs:
            os.utime(log, (latest + 59, latest + 59))
        self.assertEqual(verify.subscription(self.stage)["native_seats"], [1])

    def test_cached_subscription_uses_the_active_gameplay_script(self):
        self.log_fixture()
        component = "Applying Component - CivvisRivalsAI (AddGameplayScripts)"
        script = str(self.content / "CivvisRivals.lua")
        registration = f"[102.1] GameplayScripts - Registering {script}"
        cached = self.mod.replace(f"Loading Mod - {self.path}", "Discovered 0 mods.")
        active = cached.replace(component, f"{component}\n{registration}")
        for evidence in (active, active.replace("/", "\\"),
                         self.mod.replace(component, f"{component}\n{registration}")):
            self.modding.write_text(evidence, encoding="utf-8")
            self.assertEqual(verify.subscription(self.stage)["workshop_item"], "12345")
        with self.assertRaisesRegex(ValueError, "expected 9"):
            verify.subscription(self.stage, "9")
        for evidence, error in (
            (active.replace(script, "../../../Mods/CivvisRivals.lua"), "Steam Workshop item"),
            (active.replace("CivvisRivals.lua", "Unrelated.lua"), "did not load AI fix"),
            (active.replace(component, "Applying Component - Other (AddGameplayScripts)"), "did not load AI fix"),
            (active + "\n" + cached, "did not load AI fix"),
            (cached + "\n" + registration, "did not load AI fix"),
            (active + "\n" + f"Loading Mod - {self.path.replace('12345', '45678')}", "Multiple copies"),
        ):
            with self.subTest(error=error), self.assertRaisesRegex(ValueError, error):
                self.modding.write_text(evidence, encoding="utf-8")
                verify.subscription(self.stage)

    def test_sideload_stale_match_or_another_item_cannot_pass_as_a_subscription(self):
        self.log_fixture()
        manual = f"../../../DLC/Rivals/{rivals.MANIFEST}"
        for evidence, error in (
            (self.mod.replace("Detected 1", "Detected 0"), "No Steam subscriptions"),
            (self.mod.replace(self.path, manual), "Steam Workshop item"),
            (self.mod.replace("289070", "123"), "Steam Workshop item"),
            (self.mod.replace(self.path, "Other.modinfo"), "did not load AI fix"),
            (self.mod + f"\nLoading Mod - {manual}", "Multiple copies"),
            (self.mod + "\nApplying Component - CivvisControlAgentUI (AddUserInterfaces)", "desktop controller"),
            (self.mod.replace("CivvisSetup.sql", "Unrelated.sql"), "setup options"),
            (self.mod.replace("Target in-game actions", "Earlier actions"), "new match"),
            (self.mod.replace("Finished Apply Components", "Interrupted"), "Finished Apply"),
            (self.mod + "\nTarget in-game actions (in order of application):\nNo active mods.", "target mods"),
            (self.mod + "\nModding Framework - Applying Components\n", "no UpdateDatabase"),
            (self.mod + "\nSubscription Service - Detected 0 subscriptions", "No Steam subscriptions"),
        ):
            with self.subTest(error=error), self.assertRaisesRegex(ValueError, error):
                self.modding.write_text(evidence, encoding="utf-8")
                verify.subscription(self.stage)

    def test_stale_or_ambiguous_ai_logs_are_not_verified(self):
        self.log_fixture()
        os.utime(self.ai, (10, 10))
        with self.assertRaisesRegex(ValueError, "predates"):
            verify.subscription(self.stage)
        for text, error in (
            ("broken", "columns"),
            (self.header + self.record + "10, 0,\n", "Incomplete turn"),
            (self.header + self.record + "1, 1, CIVVIS_TRADE, Following\n", "turn reset"),
            (self.header + "2, 1, CIVVIS_OTHER, Following\n", "Unknown"),
        ):
            with self.subTest(error=error), self.assertRaisesRegex(ValueError, error):
                self.ai.write_text(text, encoding="utf-8")
                verify.subscription(self.stage)
        self.ai.unlink()
        with self.assertRaisesRegex(ValueError, "Enable AI logging"):
            verify.subscription(self.stage)
        self.core.write_text(self.players * 2, encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "single test match"):
            verify.subscription(self.stage)

    def test_strategy_version_uses_the_build_commit_day_when_known(self):
        with patch("_common.git", return_value="2026-12-24\n"):
            payload = rivals.release()
        self.assertIn('local strategyVersion = "20261224"', payload["CivvisReport.lua"])
        with patch("_common.git", side_effect=FileNotFoundError):
            self.assertIn('local strategyVersion = ""', rivals.release()["CivvisReport.lua"])

    @unittest.skipIf(LuaRuntime is None, "separately covered by the lua5.1 control-mod job")
    def test_built_scripts_in_lua51(self):
        rt = LuaRuntime()
        rt.globals().built = rt.table_from(rivals.release())
        path = install.MOD_SOURCE / "workshop_rivals_test.lua"
        rt.execute(path.read_text(encoding="utf-8"))

    @unittest.skipIf(LuaRuntime is None, "separately covered by the lua5.1 control-mod job")
    def test_a_trial_build_plays_by_the_same_rules(self):
        rt = LuaRuntime()
        rt.globals().built = rt.table_from(
            {**rivals.trial_files(), "CivvisSetup.sql": rivals.files()["CivvisSetup.sql"]})
        rt.execute(rivals.trial_names((install.MOD_SOURCE / "workshop_rivals_test.lua").read_text(encoding="utf-8")))

    def test_a_trial_build_is_the_same_mod_and_shares_no_name(self):
        # Without the app's half, which no trial has and whose agent knows both builds' names.
        published, trial = rivals.own_ai(), rivals.trial_files()
        self.assertNotIn(rivals.MOD_ID, "".join(trial.values()))
        self.assertFalse(published.keys() & trial.keys())
        quoted = re.compile(r"""["'](C(?:IVVIS|ivvis|IVTRY)[A-Za-z0-9_]*)["']|ExposedMembers\.(\w+)|GameEvents\.(Civvis\w+)""")
        shared = {name for payload in (published,) for text in payload.values()
                  for found in quoted.findall(text) for name in found if name} & {
                  name for text in trial.values() for found in quoted.findall(text) for name in found if name}
        # Both reports read the same saved difficulties (including the
        # Firaxis half of a split table) and outstanding units.
        self.assertEqual(shared, {"CIVVIS_LINEUP", "CIVVIS_OPEN_BOOK", "CIVVIS_SHOW_STRATEGIES", "CivvisHandicapLevel",
                                  "CivvisHandicapDifficulty", "CivvisHandicapStockLevel", "CivvisHandicapOpeningWarriors",
                                  "CivvisHandicapWaitingCities"})
        self.assertEqual(published["CivvisRivals.lua"].split("\n", 1)[0], trial["CivvisTrialRivals.lua"].split("\n", 1)[0],
                         "one build, one stamp")


class NativeLists(unittest.TestCase):
    TABLES = """
        CREATE TABLE Types(Type PRIMARY KEY, Kind);
        CREATE TABLE Strategies(StrategyType PRIMARY KEY, NumConditionsNeeded);
        CREATE TABLE StrategyConditions(StrategyType PRIMARY KEY, ConditionFunction, StringValue, ThresholdValue);
        CREATE TABLE AiListTypes(ListType PRIMARY KEY);
        CREATE TABLE AiLists(ListType PRIMARY KEY, System, LeaderType);
        CREATE TABLE Strategy_Priorities(StrategyType, ListType PRIMARY KEY);
        CREATE TABLE AiFavoredItems(ListType, Item, Value, Favored DEFAULT 1, PRIMARY KEY(ListType, Item));
        CREATE TABLE DistrictReplaces(CivUniqueDistrictType, ReplacesDistrictType);
        CREATE TABLE BuildingReplaces(CivUniqueBuildingType, ReplacesBuildingType);
        CREATE TABLE UnitReplaces(CivUniqueUnitType, ReplacesUnitType);
        CREATE TABLE TriggeredBehaviorTrees(TriggerType PRIMARY KEY);
        CREATE TABLE Leaders(LeaderType PRIMARY KEY, Name, InheritFrom);
        CREATE TABLE Requirements(RequirementId PRIMARY KEY, RequirementType);
        CREATE TABLE RequirementArguments(RequirementId, Name, Value, PRIMARY KEY(RequirementId, Name));
        CREATE TABLE RequirementSets(RequirementSetId PRIMARY KEY, RequirementSetType);
        CREATE TABLE RequirementSetRequirements(RequirementSetId, RequirementId, PRIMARY KEY(RequirementSetId, RequirementId));
        CREATE TABLE Modifiers(ModifierId PRIMARY KEY, ModifierType, SubjectRequirementSetId);
        CREATE TABLE ModifierArguments(ModifierId, Name, Value, PRIMARY KEY(ModifierId, Name));
        CREATE TABLE Notifications(NotificationType PRIMARY KEY, SeverityType, Icon);
        CREATE TABLE Yields(YieldType PRIMARY KEY);
        CREATE TABLE PseudoYields(PseudoYieldType PRIMARY KEY);
        CREATE TABLE UnitPromotionClasses(PromotionClassType PRIMARY KEY);
        CREATE TABLE Units(UnitType PRIMARY KEY);
        CREATE TABLE Buildings(BuildingType PRIMARY KEY);
        CREATE TABLE Districts(DistrictType PRIMARY KEY);
        CREATE TABLE Technologies(TechnologyType PRIMARY KEY);
        CREATE TABLE Civics(CivicType PRIMARY KEY);
        CREATE TABLE Projects(ProjectType PRIMARY KEY);
        CREATE TABLE DiplomaticActions(DiplomaticActionType PRIMARY KEY);
        CREATE TABLE AiOperationTypes(OperationType PRIMARY KEY, Value INTEGER DEFAULT 0);
        CREATE TABLE Resolutions(ResolutionType PRIMARY KEY);
        INSERT INTO Leaders VALUES ('LEADER_DEFAULT',NULL,NULL), ('LEADER_GANDHI',NULL,'LEADER_DEFAULT'),
            ('LEADER_PETER_GREAT',NULL,'LEADER_DEFAULT'), ('LEADER_MINOR_CIV_KABUL',NULL,'LEADER_MINOR_CIV_MILITARISTIC');
        INSERT INTO TriggeredBehaviorTrees VALUES ('TRIGGER_RELIGION_FOUNDED');
        INSERT INTO DistrictReplaces VALUES ('DISTRICT_LAVRA','DISTRICT_HOLY_SITE');
        INSERT INTO BuildingReplaces VALUES ('BUILDING_PRASAT','BUILDING_TEMPLE');
        INSERT INTO AiOperationTypes(OperationType) VALUES ('CITY_ASSAULT'), ('OP_SETTLE');
        INSERT INTO AiFavoredItems(ListType, Item, Value) VALUES ('BaseOperationsLimits','CITY_ASSAULT',1);
        INSERT INTO AiFavoredItems(ListType, Item, Value) VALUES ('BaseOperationsLimits','OP_SETTLE',1);
        INSERT INTO AiFavoredItems(ListType, Item, Value) VALUES ('DefaultCitySettlement','SETTLEMENT_MIN_VALUE_NEEDED',30);
    """

    @staticmethod
    def seed_items(db: sqlite3.Connection, keys) -> None:
        target_tables = {
            "YIELD_": ("Yields", "YieldType"),
            "PSEUDOYIELD_": ("PseudoYields", "PseudoYieldType"),
            "PROMOTION_CLASS_": ("UnitPromotionClasses", "PromotionClassType"),
            "UNIT_": ("Units", "UnitType"),
            "BUILDING_": ("Buildings", "BuildingType"),
            "DISTRICT_": ("Districts", "DistrictType"),
            "TECH_": ("Technologies", "TechnologyType"),
            "CIVIC_": ("Civics", "CivicType"),
            "PROJECT_": ("Projects", "ProjectType"),
            "DIPLOACTION_": ("DiplomaticActions", "DiplomaticActionType"),
        }
        for key in keys:
            db.execute("INSERT OR IGNORE INTO Types(Type) VALUES (?)", (key,))
            for prefix, (tbl, col) in target_tables.items():
                if key.startswith(prefix):
                    db.execute(f"INSERT OR IGNORE INTO {tbl}({col}) VALUES (?)", (key,))
                    break

    def test_what_no_rival_builds_without_a_plan(self):
        """A list of a strategy cannot forbid Civ VI's AI a building, a list of every leader can, and a strategy gives a district back."""
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(self.TABLES)
            db.executemany("INSERT INTO Districts VALUES (?)", [("DISTRICT_" + name,) for name in (
                "ENCAMPMENT", "HOLY_SITE", "LAVRA", "THEATER", "ACROPOLIS", "CAMPUS")])
            db.execute("INSERT INTO DistrictReplaces VALUES ('DISTRICT_ACROPOLIS','DISTRICT_THEATER')")
            db.executescript(rivals.files()["CivvisVotes.sql"])
            db.executescript(rivals.trial_files()["CivvisTrialVotes.sql"])
            without = {"STAGES": ("TRAIT_LEADER_MAJOR_CIV", "Districts", ["DISTRICT_ACROPOLIS", "DISTRICT_THEATER"])}
            for build in ("CIVVIS", "CIVTRY"):
                for name, (leader, system, items) in without.items():
                    self.assertEqual(db.execute("""
                        SELECT LeaderType, System, Item, Favored FROM AiLists JOIN AiListTypes USING(ListType)
                        JOIN AiFavoredItems USING(ListType) WHERE ListType = ? ORDER BY Item""", (f"{build}_LEADER_{name}",)).fetchall(),
                        [(leader, system, item, 0) for item in items])
        back = {name: priorities.PRIORITIES[name]["Districts"] for name in ("STAGES",)}
        self.assertEqual(back, {"STAGES": ["THEATER"]})

    def test_every_leader_votes_against_whoever_leads(self):
        votes = rivals.files()["CivvisVotes.sql"]
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(self.TABLES)
            db.executescript(votes)
            for table in ("AiListTypes", "AiLists", "AiFavoredItems"):
                self.assertEqual(db.execute(f"SELECT count(*) FROM {table} WHERE ListType = 'CIVVIS_LEADER_VOTES'").fetchone(), (0,),
                                 "no World Congress, no list")
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(self.TABLES)
            db.executemany("INSERT INTO Types(Type) VALUES (?)",
                           [("WC_RES_DIPLOVICTORY",), ("WC_RES_WORLD_RELIGION",), ("WC_RES_LUXURY",)])
            db.executescript(votes)
            # A trial build's rows go in beside the published ones.
            db.executescript(rivals.trial_files()["CivvisTrialVotes.sql"])
            for name in ("CIVVIS", "CIVTRY"):
                self.assertEqual(db.execute("""
                    SELECT LeaderType, System, Item, Favored FROM AiLists JOIN AiListTypes USING(ListType)
                    JOIN AiFavoredItems USING(ListType) WHERE ListType = ? ORDER BY Item""", (name + "_LEADER_VOTES",)).fetchall(),
                    [("TRAIT_LEADER_MAJOR_CIV", "Resolutions", "WC_RES_" + item, 0) for item in ("DIPLOVICTORY", "WORLD_RELIGION")])

    def test_a_ruleset_gets_no_list_without_an_item(self):
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(self.TABLES)
            db.execute("INSERT INTO Types(Type) VALUES ('YIELD_PRODUCTION')")
            db.execute("INSERT INTO Yields(YieldType) VALUES ('YIELD_PRODUCTION')")
            db.executescript(priorities.sql())
            lists = {system for system, in db.execute("SELECT System FROM AiLists")}
            self.assertIn("Yields", lists)
            self.assertNotIn("PseudoYields", lists)
            for table in ("Strategy_Priorities", "AiListTypes"):
                self.assertEqual(db.execute(f"SELECT ListType FROM {table} EXCEPT SELECT ListType FROM AiLists").fetchall(), [], table)

    def test_helper_stands_down_when_steam_updates_before_the_next_app_launch(self):
        item = rivals.files()
        info = ET.fromstring(item[rivals.MANIFEST])
        for supplement in (True, False):
            with self.subTest(supplement=supplement), tempfile.TemporaryDirectory() as tmp:
                root = solo.build(Path(tmp), supplement=supplement)
                helper = ET.parse(root / solo.MANIFEST)
                files = {node.text for node in helper.findall("Files/File")}
                self.assertTrue(files.isdisjoint(item))
                self.assertEqual(files, {p.name for p in root.iterdir()} - {solo.MANIFEST})
                self.assertIn("NotificationPanel_CivvisCompanion.lua", files)
                self.assertIn("CivvisCompanionSoloBody.lua", files)
                self.assertEqual((root / "CivvisCompanionSoloBody.lua").read_text(encoding="utf-8"), solo.body())
                ids = {a.get("id") for a in helper.findall("InGameActions/*")}
                self.assertTrue(ids.isdisjoint(a.get("id") for a in info.findall("InGameActions/*")))
                criteria = {c.get("id") for c in helper.findall("ActionCriteria/Criteria")}
                for action in helper.findall("InGameActions/*"):
                    if action.get("criteria"):
                        self.assertIn(action.get("criteria"), criteria)
                    for node in action.findall("File"):
                        self.assertIn(node.text, files)
                        if node.text.endswith(".xml"):
                            self.assertIn(node.text[:-4] + ".lua", files)
                for name in files:
                    if not name.endswith(".lua") or name.endswith("SoloBody.lua"):
                        continue
                    script = (root / name).read_text(encoding="utf-8")
                    self.assertIn("CIVVIS_COMPANION_SEATS", script.splitlines()[0])
                    if "SoloAgent" in name:
                        self.assertIn('include("CivvisCompanionSoloBody")', script)
                    if LuaRuntime:
                        # No host objects. A stale helper must return before even
                        # reading its settings or registering an event.
                        LuaRuntime().execute("GlobalParameters = {}\n" + script)
                        if name == "CivvisCompanionBonuses.lua":
                            LuaRuntime().execute("GlobalParameters = {CIVVIS_COMPANION_SEATS=1, "
                                                 "CIVVIS_CONTROL_BONUSES=1}\n" + script)

                def order(mod, name):
                    action, = [a for a in mod.findall("InGameActions/UpdateDatabase") if a.findtext("File") == name]
                    return int(action.findtext("Properties/LoadOrder"))

                name = "CivvisCompanionSolo.sql"
                self.assertGreater(order(helper, name), order(info, "CivvisSolo.sql"))
                for updated in (False, True):
                    with closing(sqlite3.connect(":memory:")) as db:
                        db.executescript(self.TABLES + "CREATE TABLE GlobalParameters(Name PRIMARY KEY, Value);")
                        db.executescript(priorities.sql())
                        if updated:
                            db.executescript(item["CivvisSolo.sql"])
                        before = db.total_changes
                        db.executescript((root / name).read_text(encoding="utf-8"))
                        if updated:
                            self.assertEqual(db.total_changes, before)
                        self.assertEqual(db.execute("SELECT Value FROM GlobalParameters WHERE Name="
                                                    "'CIVVIS_COMPANION_SEATS'").fetchall(),
                                         [] if updated else [("1",)])
                        self.assertEqual(db.execute("SELECT count(*) FROM StrategyConditions WHERE "
                                                    "StringValue='CivvisSoloPlays'").fetchone(), (1,))

    def test_no_plans_for_a_seat_the_engine_plays(self):
        """`CivvisSolo.sql`: what a player may have is the sum of its lists, a playbook's included."""
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(self.TABLES)
            db.executescript("""
                INSERT INTO AiLists VALUES ('BaseOperationsLimits','AiOperationTypes','TRAIT_LEADER_MAJOR_CIV'),
                    ('PerWarOperationsLimits','PerWarOperationTypes','TRAIT_LEADER_MAJOR_CIV');
                INSERT INTO AiFavoredItems(ListType, Item, Value) VALUES ('PerWarOperationsLimits','CITY_ASSAULT',1);""")
            db.executescript(priorities.sql())
            db.executescript(rivals.files()["CivvisSolo.sql"])
            seat = db.execute("""
                SELECT System, ListType FROM StrategyConditions JOIN Strategies USING(StrategyType)
                JOIN Strategy_Priorities USING(StrategyType) JOIN AiListTypes USING(ListType) JOIN AiLists USING(ListType)
                WHERE StringValue = 'CivvisSoloPlays' AND ConditionFunction = 'Call Lua Function'""").fetchall()
            self.assertEqual({system for system, _ in seat}, {"AiOperationTypes", "PerWarOperationTypes"})
            left = db.execute("""
                SELECT System, Item, sum(Value) FROM AiLists JOIN AiFavoredItems USING(ListType)
                WHERE System LIKE '%OperationTypes' GROUP BY System, Item""").fetchall()
            self.assertEqual({(system, item) for system, item, _ in left},
                             {("AiOperationTypes", "CITY_ASSAULT"), ("AiOperationTypes", "OP_SETTLE"),
                              ("PerWarOperationTypes", "CITY_ASSAULT")})
            self.assertTrue(all(value < 0 for *_, value in left), left)

    def test_civ_vi_moves_only_the_spies_of_players_it_plays_itself(self):
        """`CivvisSolo.sql`: the step goes from every leader's list to a strategy no engine seat follows."""
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(self.TABLES)
            db.executescript("""
                INSERT INTO AiLists VALUES ('DefaultTriggeredTrees','TriggeredTrees','TRAIT_LEADER_MAJOR_CIV');
                INSERT INTO AiFavoredItems(ListType, Item) VALUES ('DefaultTriggeredTrees','TRIGGER_AVAILABLE_SPY'),
                    ('DefaultTriggeredTrees','TRIGGER_CITY_CAPTURED');""")
            db.executescript(priorities.sql())
            sql = rivals.files()["CivvisSolo.sql"]
            db.executescript(sql)
            db.executescript(sql)  # the app's copy loads after the Workshop item's
            self.assertEqual(db.execute("SELECT Item FROM AiFavoredItems WHERE ListType = 'DefaultTriggeredTrees'"
                                        ).fetchall(), [("TRIGGER_CITY_CAPTURED",)])
            self.assertEqual(db.execute("""
                SELECT StringValue, NumConditionsNeeded, System, Favored, Kind FROM AiFavoredItems
                JOIN AiListTypes USING(ListType) JOIN AiLists USING(ListType) JOIN Strategy_Priorities USING(ListType)
                JOIN Strategies USING(StrategyType) JOIN StrategyConditions USING(StrategyType)
                JOIN Types ON Type = StrategyType
                WHERE Item = 'TRIGGER_AVAILABLE_SPY' AND ConditionFunction = 'Call Lua Function'""").fetchall(),
                [("CivvisSoloSpares", 1, "TriggeredTrees", 1, "KIND_VICTORY_STRATEGY")])

    def test_civ_vi_takes_the_dedications_an_engine_seat_wants(self):
        """`CivvisSolo.sql`: one strategy favors each Dedication, another rules it out, and the seat says which."""
        sql = rivals.files()["CivvisSolo.sql"]
        lists = """
            SELECT ThresholdValue, Item, Favored, System, NumConditionsNeeded, Kind, count(*) FROM AiFavoredItems
            JOIN AiListTypes USING(ListType) JOIN AiLists USING(ListType) JOIN Strategy_Priorities USING(ListType)
            JOIN Strategies USING(StrategyType) JOIN StrategyConditions USING(StrategyType) JOIN Types ON Type = StrategyType
            WHERE ConditionFunction = 'Call Lua Function' AND StringValue = 'CivvisSoloWants'
            GROUP BY ThresholdValue ORDER BY ThresholdValue"""
        for dedications in ((), ("RELIGIOUS", "CULTURAL", "INFRASTRUCTURE")):
            with self.subTest(dedications=dedications), closing(sqlite3.connect(":memory:")) as db:
                db.executescript(self.TABLES)
                db.executemany("INSERT INTO Types(Type, Kind) VALUES (?, 'KIND_COMMEMORATION')",
                               [("COMMEMORATION_" + name,) for name in dedications])
                db.executescript(priorities.sql())
                db.executescript(sql)
                db.executescript(sql)  # the app's copy loads after the Workshop item's
                # CivvisSolo.lua counts them by name too, plus 100 for those the seat does not want.
                self.assertEqual(db.execute(lists).fetchall(), [
                    (number + 100 * (1 - favored), "COMMEMORATION_" + name, favored, "Commemorations", 1, "KIND_VICTORY_STRATEGY", 2)
                    for favored in (1, 0) for number, name in enumerate(sorted(dedications), 1)])

    def test_ruleset_filter_and_special_replacements(self):
        shipped = set(json.loads((rivals.DATA / "civ6_type_names.json").read_text(encoding="utf-8")))
        available = set()
        for groups in priorities.PRIORITIES.values():
            for system, entries in groups.items():
                for item in entries:
                    key = priorities.PREFIXES[system] + item
                    if system in ("Districts", "Buildings", "Units", "Projects"):
                        self.assertIn(key, shipped)
                    if system not in ("AiOperationTypes", "SettlementPreferences", "TriggeredTrees"):
                        available.add(key)
        # A ruleset without Gathering Storm should not get unsupported projects.
        available.remove("PROJECT_LAUNCH_EXOPLANET_EXPEDITION")
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(self.TABLES)
            self.seed_items(db, available)
            db.execute("INSERT OR IGNORE INTO Districts(DistrictType) VALUES ('DISTRICT_LAVRA')")
            db.execute("INSERT OR IGNORE INTO Buildings(BuildingType) VALUES ('BUILDING_PRASAT')")
            db.executescript(priorities.sql())
            # A trial build's rows go in beside the published ones.
            db.executescript(rivals.trial_files()["CivvisTrialPriorities.sql"])
            self.assertEqual(*(db.execute(f"SELECT count(*) FROM AiFavoredItems WHERE ListType GLOB '{name}_*'").fetchone()
                               for name in ("CIVVIS", "CIVTRY")))
            items = dict(db.execute("SELECT Item, Value FROM AiFavoredItems WHERE ListType GLOB 'CIVVIS_*'"))
            self.assertIn("DISTRICT_LAVRA", items)
            self.assertIn("BUILDING_PRASAT", items)
            self.assertIn("CITY_ASSAULT", items)
            settle = dict(db.execute("SELECT Item, Value FROM AiFavoredItems WHERE ListType GLOB 'CIVVIS_SETTLE_*'"))
            self.assertEqual((settle["OP_SETTLE"], settle["SETTLEMENT_MIN_VALUE_NEEDED"]), (1, -20))
            self.assertNotIn("SETTLEMENT_DECAY_TURNS", items, "a ruleset without the native default")
            against = {}
            for plan, item in db.execute("""SELECT StrategyType, Item FROM AiFavoredItems JOIN Strategy_Priorities USING(ListType)
                    WHERE Favored = 0 AND ListType GLOB 'CIVVIS_*'"""):
                against.setdefault(plan[len("CIVVIS_"):], set()).add(item)
            wary = against.pop("WARY")
            self.assertEqual(len(wary), 8, "what a rival does not offer a leader about to win")
            self.assertTrue(all(re.search("FRIENDSHIP|ALLIANCE", item) for item in wary), wary)
            # The dedications that do nothing for its plan. A rival on the way of a religion keeps Civ VI's own choice.
            self.assertTrue(against.keys().isdisjoint({"FOUND", "TEMPLE", "SPREAD"}))
            self.assertEqual(set().union(*against.values()), {"COMMEMORATION_RELIGIOUS", "COMMEMORATION_INFRASTRUCTURE", "COMMEMORATION_EXPLORATION"})
            for plan in against:
                self.assertEqual(len(priorities.PRIORITIES[plan]["Commemorations"]), 5, plan)
            self.assertIn("TRIGGER_RELIGION_FOUNDED", items, "a founder launches an Inquisition")
            self.assertNotIn("TRIGGER_RELIGIOUS_CITY_CONVERTED", items, "a trigger this ruleset does not have")
            self.assertNotIn("PROJECT_LAUNCH_EXOPLANET_EXPEDITION", items)
            self.assertEqual(db.execute("SELECT Value FROM AiFavoredItems WHERE ListType='BaseOperationsLimits'").fetchone(), (1,))
            plans = dict(db.execute("""
                SELECT ThresholdValue, StrategyType FROM StrategyConditions
                JOIN Strategies USING(StrategyType) JOIN Strategy_Priorities USING(StrategyType)
                JOIN AiLists USING(ListType) JOIN AiListTypes USING(ListType)
                JOIN AiFavoredItems USING(ListType)
                WHERE StringValue='CivvisRivalsActive' AND ConditionFunction='Call Lua Function'
            """))
            self.assertEqual(plans, {i: "CIVVIS_" + key for i, key in enumerate(priorities.PRIORITIES, 1)})
            # One opinion for each leader, its own and no city-state's, in both builds.
            for name in ("CIVVIS", "CIVTRY"):
                fears = {}
                for modifier, leader, key, value in db.execute("""
                    SELECT ModifierId, l.Value, a.Name, a.Value FROM Modifiers JOIN ModifierArguments a USING(ModifierId)
                    JOIN RequirementSets ON SubjectRequirementSetId = RequirementSetId
                    JOIN RequirementSetRequirements USING(RequirementSetId)
                    JOIN Requirements USING(RequirementId) JOIN RequirementArguments l USING(RequirementId)
                    WHERE ModifierId GLOB ?||'_FEARS_*' AND l.Name = 'LeaderType'
                        AND RequirementType = 'REQUIREMENT_PLAYER_LEADER_TYPE_MATCHES'""", (name,)):
                    self.assertEqual(modifier, f"{name}_FEARS_{leader}")
                    fears.setdefault(leader, {})[key] = value
                self.assertEqual(fears.keys(), {"LEADER_GANDHI", "LEADER_PETER_GREAT"})
                for arguments in fears.values():
                    self.assertEqual(arguments, {"InitialValue": "-30", "ReductionValue": "-1", "ReductionTurns": "1",
                                                 "SimpleModifierDescription": "LOC_DIPLO_MODIFIER_CLOSE_TO_VICTORY"})
            # Mathematics and Diplomatic Service can arrive after ENVOYS
            # gives way to CONGRESS. Keep the Quarter and both buildings.
            for stage in ("ENVOYS", "CONGRESS"):
                with self.subTest(stage=stage):
                    targets = set(db.execute("""
                        SELECT System, Item FROM Strategy_Priorities
                        JOIN AiLists USING(ListType) JOIN AiFavoredItems USING(ListType)
                        WHERE StrategyType = ?
                    """, ("CIVVIS_" + stage,)))
                    self.assertIn(("Districts", "DISTRICT_DIPLOMATIC_QUARTER"), targets)
                    self.assertIn(("Buildings", "BUILDING_CONSULATE"), targets)
                    self.assertIn(("Buildings", "BUILDING_CHANCERY"), targets)

    def test_mod_sql_compatibility_res_bbg_aiplus_rhai(self):
        """Real Era Stop stale Types, BBG deleted Resolutions, AI+ invalid ops, RHAI late ops."""
        payload = rivals.files()
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(self.TABLES)
            # Stale Types rows (Real Era Stop leaves Types intact while deleting Buildings/Techs)
            # plus a dangling BuildingReplaces row (BBG/RES deleting a unique replacement).
            db.executemany("INSERT OR IGNORE INTO Types(Type) VALUES (?)",
                           [("TECH_COMPUTERS",), ("BUILDING_BROADCAST_CENTER",), ("BUILDING_WALLS",),
                            ("BUILDING_TSIKHE",), ("WC_RES_DIPLOVICTORY",), ("WC_RES_WORLD_RELIGION",)])
            db.execute("INSERT INTO Buildings(BuildingType) VALUES ('BUILDING_WALLS')")
            db.execute("INSERT INTO BuildingReplaces VALUES ('BUILDING_TSIKHE', 'BUILDING_WALLS')")
            # AI+ writes invalid items into AiOperationTypes lists.
            db.executescript("""
                INSERT INTO AiLists VALUES ('AIPlusOps','AiOperationTypes','TRAIT_LEADER_MAJOR_CIV'),
                    ('PerWarOperationsLimits','PerWarOperationTypes','TRAIT_LEADER_MAJOR_CIV');
                INSERT INTO AiFavoredItems(ListType, Item, Value) VALUES
                    ('AIPlusOps', 'PSEUDOYIELD_UNIT_COMBAT', 1),
                    ('AIPlusOps', 'OP_NAVAL_SETTLE', 1),
                    ('PerWarOperationsLimits', 'CITY_ASSAULT', 1),
                    ('PerWarOperationsLimits', 'OP_NAVAL_SETTLE', 1);
            """)
            # CivvisSolo.sql loads at LoadOrder 950; then RHAI v5 loads late operations.
            db.executescript(payload["CivvisSolo.sql"])
            db.execute("INSERT INTO AiOperationTypes(OperationType) VALUES ('OP_RH_NUKE_WATCH')")
            db.execute("INSERT INTO AiFavoredItems(ListType, Item, Value) VALUES ('PerWarOperationsLimits', 'OP_RH_NUKE_WATCH', 1)")
            # CivvisPriorities.sql runs at LoadOrder 300000100 after mods.
            db.executescript(payload["CivvisPriorities.sql"])
            # Neither stale Types nor dangling BuildingReplaces appear in AiFavoredItems.
            civvis_items = {item for item, in db.execute(
                "SELECT Item FROM AiFavoredItems WHERE ListType GLOB 'CIVVIS_*'")}
            self.assertIn("BUILDING_WALLS", civvis_items)
            self.assertNotIn("TECH_COMPUTERS", civvis_items)
            self.assertNotIn("BUILDING_BROADCAST_CENTER", civvis_items)
            self.assertNotIn("BUILDING_TSIKHE", civvis_items)
            # AI+ invalid operations excluded; RHAI v5 late operations swept.
            plans = {item for item, in db.execute(
                "SELECT Item FROM AiFavoredItems WHERE ListType = 'CIVVIS_ENGINE_SEAT_PLANS'")}
            wars = {item for item, in db.execute(
                "SELECT Item FROM AiFavoredItems WHERE ListType = 'CIVVIS_ENGINE_SEAT_WARS'")}
            self.assertEqual(plans, {"CITY_ASSAULT", "OP_SETTLE", "OP_RH_NUKE_WATCH"})
            self.assertEqual(wars, {"CITY_ASSAULT", "OP_RH_NUKE_WATCH"})
            # BBG deletes WC_RES_WORLD_RELIGION from Resolutions without deleting from Types.
            db.execute("INSERT INTO Resolutions(ResolutionType) VALUES ('WC_RES_DIPLOVICTORY')")
            db.executescript(payload["CivvisVotes.sql"])
            db.executescript(payload["CivvisVotesXP2.sql"])
            votes = [item for item, in db.execute(
                "SELECT Item FROM AiFavoredItems WHERE ListType = 'CIVVIS_LEADER_VOTES'")]
            self.assertEqual(votes, ["WC_RES_DIPLOVICTORY"])
            # When all resolutions are deleted (Real Era Stop), the empty list is removed cleanly.
            db.execute("DELETE FROM Resolutions")
            db.executescript(payload["CivvisVotesXP2.sql"])
            for table in ("AiFavoredItems", "AiLists", "AiListTypes"):
                self.assertEqual(db.execute(
                    f"SELECT count(*) FROM {table} WHERE ListType = 'CIVVIS_LEADER_VOTES'").fetchone(), (0,))

    def test_bonus_option_avoids_ynamp_sort_index_55(self):
        payload = rivals.files()
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(RivalsBuild.SETUP_TABLES + payload["CivvisSetup.sql"])
            sort_idx = dict(db.execute(
                "SELECT ParameterId, SortIndex FROM Parameters WHERE ParameterId IN ('CivvisNetworkLineup', 'CivvisBonuses')"))
            self.assertNotEqual(sort_idx["CivvisBonuses"], 55)
            self.assertGreater(sort_idx["CivvisBonuses"], sort_idx["CivvisNetworkLineup"])

    def test_setup_tooltips_clarify_offline_engine_and_all_nine_strategies(self):
        sql = (rivals.SOURCE / "CivvisSetup.sql").read_text(encoding="utf-8")
        self.assertTrue(sql.isascii(), "CivvisSetup.sql must remain strictly ASCII for Civ VI")
        self.assertNotRegex(sql, r"(?i)\brivals?\b")
        payload = rivals.files()
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(RivalsBuild.SETUP_TABLES + payload["CivvisSetup.sql"])
            lineup_desc = db.execute(
                "SELECT Description FROM Parameters WHERE ParameterId = 'CivvisLineup'"
            ).fetchone()[0]
            self.assertIn("offline Single Player AI engine, no external app", lineup_desc)
            descs = dict(db.execute(
                "SELECT Value, Description FROM DomainValues WHERE Domain = 'CivvisLineups'"
            ))
            for key, expected in (
                ("jack", "Balanced / Adaptive:"),
                ("forward", "Expansion:"),
                ("tally", "Score:"),
                ("foundry", "Industry (formerly ProdMaxxer):"),
                ("holy", "Religion (formerly HolyRoller):"),
                ("tourist", "Culture (formerly TouristTrap):"),
                ("moonshot", "Science (formerly MoonshotMaven):"),
                ("swing", "Diplomacy:"),
                ("siege", "Domination:"),
            ):
                with self.subTest(strategy=key):
                    self.assertIn(expected, descs[key])

    def test_rivals_scripts_avoid_players_pairs_and_unguarded_unit_combat_reads(self):
        payload = rivals.files()
        for name in ("CivvisRivals.lua", "CivvisReport.lua"):
            text = re.sub(r"--.*", "", payload[name])
            self.assertNotIn("pairs(Players)", text, name)
            # Modded unit rows can leave Combat or RangedCombat nil; every numeric
            # comparison on a unit row must guard nil with `or 0`.
            self.assertNotRegex(text, r"\bkind\.Combat\s*[<>]", name)
            self.assertNotRegex(text, r"\bkind\.RangedCombat\s*[<>]", name)
        # Denied settle sites must be scoped per rival seat (`spoiled[id]`) and
        # expire rather than poisoning every other rival seat for the whole game.
        report_lua = payload["CivvisReport.lua"]
        self.assertIn("spoiled[id] = spoiled[id] or {}", report_lua)
        self.assertIn("spoiled[id][index] = turn + 12", report_lua)
        self.assertNotIn("spoiled[index] = true", report_lua)

    def test_fears_include_custom_major_leaders_without_leader_default(self):
        payload = rivals.files()
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(self.TABLES)
            db.execute("DELETE FROM Leaders")
            db.executemany(
                "INSERT INTO Leaders(LeaderType, Name, InheritFrom) VALUES (?, ?, ?)",
                [
                    ("LEADER_DEFAULT", "Default", None),
                    ("LEADER_BARBARIAN", "Barbarian", None),
                    ("LEADER_FREE_CITIES", "Free Cities", None),
                    ("LEADER_MINOR_CIV_DEFAULT", "Minor Default", None),
                    ("LEADER_MINOR_CIV_GENEVA", "Geneva", "LEADER_MINOR_CIV_SCIENTIFIC"),
                    ("LEADER_CSE_HANOI", "Hanoi", "LEADER_MINOR_CIV_CSE_MARITIME"),
                    ("LEADER_TRAJAN", "Trajan", "LEADER_DEFAULT"),
                    ("LEADER_CAESAR_GREAT", "Caesar Great", None),
                    ("LEADER_MOD_ALT_ROME", "Alt Rome", "LEADER_TRAJAN"),
                ],
            )
            db.executescript(payload["CivvisPriorities.sql"])
            fears = {
                row[0]
                for row in db.execute(
                    "SELECT ModifierId FROM Modifiers WHERE ModifierId LIKE 'CIVVIS_FEARS_%'"
                )
            }
            self.assertEqual(
                fears,
                {
                    "CIVVIS_FEARS_LEADER_TRAJAN",
                    "CIVVIS_FEARS_LEADER_CAESAR_GREAT",
                    "CIVVIS_FEARS_LEADER_MOD_ALT_ROME",
                },
            )

    def test_mp_determinism_and_autosave_rewind_safety(self):
        work_lua = (rivals.SOURCE / "Work.lua").read_text(encoding="utf-8")
        cities_lua = (rivals.SOURCE / "Cities.lua").read_text(encoding="utf-8")
        cards_lua = (rivals.SOURCE / "Cards.lua").read_text(encoding="utf-8")
        crew_lua = (rivals.SOURCE / "Crew.lua").read_text(encoding="utf-8")
        settle_lua = (rivals.SOURCE / "Settle.lua").read_text(encoding="utf-8")
        deals_lua = (rivals.SOURCE / "Deals.lua").read_text(encoding="utf-8")

        # 1. Work.lua: pantheon ties break deterministically by lowest Belief Index,
        # and denied/barred caches clear on autosave rewind.
        self.assertIn("value == best and choice and row.Index < choice.Index", work_lua)
        self.assertIn("if turn and denied._turn and turn < denied._turn then denied = {} end", work_lua)
        self.assertIn("if turn and barred._turn and turn < barred._turn then barred = {} end", work_lua)

        # 2. Cities.lua: powerPlants is an ordered array (no pairs(powerPlants) hash walk
        # or overwriting an active power plant), Statue placement picks lowest plot index
        # instead of arbitrary next(), and holdOn/directCities purge future-turn caches on rewind.
        self.assertNotIn(" in pairs(powerPlants)", cities_lua)
        self.assertIn(" in ipairs(powerPlants)", cities_lua)
        self.assertIn('{"BUILDING_COAL_POWER_PLANT", "RESOURCE_COAL"}', cities_lua)
        self.assertNotIn("next(offer and offer[CityOperationResults.PLOTS]", cities_lua)
        self.assertIn("if now < last.turn then", cities_lua)
        self.assertIn("if now and citiesTurn and now < citiesTurn then", cities_lua)

        # 3. Cards.lua: 0-indexed policy slots iterate 0..total-1 instead of pairs(slots).
        self.assertNotIn(" in pairs(slots)", cards_lua)

        # 4. Crew.lua, Settle.lua & Deals.lua: autosave rewind purges future-turn state.
        self.assertIn("if own.turn and turn < own.turn then", crew_lua)
        self.assertIn("if crewTurn and turn < crewTurn then refused, aims, sent = {}, {}, {} end", crew_lua)
        self.assertIn("counted[id].turn <= turn", settle_lua)
        self.assertIn("if settleTurn and turn < settleTurn then", settle_lua)
        self.assertIn("value == best.value and place.index < best.index", settle_lua)
        self.assertIn("asked, vetoed, dealTurn = {}, {}, turn", deals_lua)


if __name__ == "__main__":
    unittest.main()
