"""Private CPL match checks using small, offline Firaxis observations."""

from __future__ import annotations

import copy
import json
import sqlite3
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_match as match  # noqa: E402

try:
    from lupa.lua51 import LuaRuntime
except ImportError:
    LuaRuntime = None

PRESET = {
    "Game": {"BBCC_SETTING": "1", "BBCC_SETTING_YIELD": "0", "BARBS_SETTING": "-1",
             "EXCLUDE_NATURAL_WONDERS": ["FEATURE_BERMUDA_TRIANGLE", "FEATURE_MATTERHORN", "FEATURE_NAMIB"],
             "GAME_REALISM": "0", "CPL_SMARTTIMER": "0"},
    "Map": {"MAP_SIZE": "MAPSIZE_STANDARD", "world_age": "1", "BBSRidge": "1", "resources": "2", "BBSStratRes": "0"},
}
BUILD = "abc123abc123"
RHAI = match.rival_mods.REGISTRY[match.RHAI].mod_id


def fixture(request, control=False):
    settings = dict(ruleset=request["RuleSet"], speed=request["GameSpeed"], era=request["StartEra"],
                    map_size=request["MapSize"], map_script=request["MapScript"], wonders="FEATURE_ULURU",
                    complete="yes", bbm="true", placement="true", spacing=10, board="84x54/455",
                    minors=",".join(f"CIVILIZATION_CS{i}@{i}:2" for i in range(12)), opening_turn=1,
                    limit=42, speed_limit=42, simultaneous=-20, phase=-20, territorial="false",
                    unassisted=1, stock_modifiers=0, rhai_fair=1, sync_seed=request["GameSeed"], seed=request["MapSeed"])
    for prefix in ("Game", "Map"):
        settings.update({prefix.lower() + "." + k: match.value_text(v) for k, v in request[prefix + "Values"].items()})
    settings.update({"active." + release.mod_id: "true" for release in match.cpl.RELEASES})
    settings["active." + RHAI] = "true"
    settings["active." + match.rivals.TRIAL_ID] = "false" if control else "true"
    majors = []
    for slot, side in enumerate((0, 1, 1, 0, 1, 0, 0, 1)):
        values = dict(start=f"{slot * 10 + 3},8", team=side, difficulty="DIFFICULTY_PRINCE",
                      cheat=0, expansion="4:1:3,8:1:5,12:1:7", leader=f"LEADER_{slot}", continent=slot // 2, minor=7, rings="true", water="true")
        settings.update({f"{key}.{slot}": value for key, value in values.items()})
        major = dict(player=slot, team=side, leader=values["leader"])
        if not control and side:
            major.update(fix="swing|swing|0|0", fix_job="FOUND/-")
        majors.append(major)
    seat = dict(kind="seat", players=8, city_states=12, map="Lakes.lua", ruleset="RULESET_EXPANSION_2",
                difficulty="DIFFICULTY_PRINCE", game_seed=request["GameSeed"], map_seed=request["MapSeed"],
                max_turns=250, speed="GAMESPEED_ONLINE", size="MAPSIZE_STANDARD", start_era="ERA_ANCIENT",
                modes=[], victories=dict.fromkeys(["score", "technology", "religious", "culture",
                                                    "diplomatic", "conquest"], True),
                rival_mods=[RHAI] if control else [RHAI, match.rivals.TRIAL_ID])
    play = dict(kind="autoplay", observe=-1, started=True)
    if not control:
        play.update(ai_fix_trial=True, ai_fix_seats="1,2,4,7", ai_fix_lineup="mixed", ai_fix_build=BUILD)
    return settings, [seat, play, dict(kind="turn", turn=2, majors=majors),
                      dict(kind="victory", team=1, victory_type="VICTORY_CULTURE", turn=122, won=False)]


class MatchChecks(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name)
        (self.path / "Database.log").write_text("[Configuration] loaded")
        self.request = match.setup("matchA", "lakes", PRESET)
        self.values, self.events = fixture(self.request)

    def audit(self, ending="won on turn 122", until=250, control=False, review="CPLREVIEW complete"):
        lines = [f"CIVVISCPL {k}={v}" for k, v in self.values.items()]
        (self.path / "Automation.log").write_text("\n".join(lines + ["CPLACTIVE 1 0 0,1", "CPLACTIVE 2 3 3", review]))
        (self.path / "events.jsonl").write_text("".join(json.dumps(row) + "\n" for row in self.events))
        result = match.audit(self.path, self.request, control, BUILD, ending, until)
        result["inputs"] = {"host": "test", "database": {"victories": {"profile": "bbg_default"}}}
        return result

    def test_stock_games_require_an_explicit_readback_on_both_sides(self):
        for control in (True, False):
            with patch.object(match.cpl, "preset", return_value=PRESET):
                game = match.Match(1, "matchA", "lakes", 4, control, stock=True)
            request = game.setup
            self.assertEqual(request["RivalMods"], [])
            values, events = fixture(request, control)
            self.assertTrue(match.check_seats(request, values, events, control, BUILD))
            events[0]["rival_mods"].remove(RHAI)
            self.assertEqual(match.check_seats(request, values, events, control, BUILD), [])
            del events[0]["rival_mods"]
            self.assertTrue(match.check_seats(request, values, events, control, BUILD))
            actual = {k: match.value_text(v) for k, v in values.items()}
            self.assertTrue(match.validate_settings(request, actual, control))
            actual["active." + RHAI] = "false"
            self.assertTrue(match.validate_settings(request, actual, control))
            actual["rhai_fair"] = "0"
            self.assertTrue(request["CaptureGrid"])
            self.assertIn("grid = absent, expected v1", match.validate_settings(request, actual, control))
            actual["grid"] = "v1"
            self.assertEqual(match.validate_settings(request, actual, control), [])
            self.assertTrue(match.validate_settings(self.request, actual, control))
            del request["RivalMods"]
            self.assertTrue(match.validate_settings(request, actual, control))

    def test_empty_mission_set_is_installed_without_the_rhai_marker(self):
        with sqlite3.connect(":memory:") as db:
            db.executescript("CREATE TABLE RequirementSets (RequirementSetId, RequirementSetType);"
                             "CREATE TABLE RequirementSetRequirements (RequirementSetId, RequirementId);"
                             + match.EMPTY_SET)
            conditions = set(db.execute("SELECT * FROM RequirementSetRequirements"))
            self.assertEqual(conditions, {(match.rival_fair.NEVER, "REQUIRES_PLAYER_IS_HUMAN"),
                                          (match.rival_fair.NEVER, "REQUIRES_PLAYER_IS_AI")})
            self.assertEqual(db.execute("SELECT * FROM RequirementSets").fetchone(),
                             (match.rival_fair.NEVER, "REQUIREMENTSET_TEST_ALL"))

    def test_actual_victory_uses_the_team_not_observer_won(self):
        result = self.audit()
        self.assertEqual(result["errors"], [])
        self.assertEqual(result["technical_review"], [])
        self.assertEqual(result["outcome"], dict(team=1, victory="VICTORY_CULTURE", turn=122))
        self.assertIs(result["opposing_teams_active_together"], False)

    def test_pair_requires_same_initial_state_and_opposite_arms(self):
        game = self.audit()
        self.values, self.events = fixture(self.request, control=True)
        control = self.audit(control=True)
        self.assertEqual(match.compare(game, control), [])
        self.assertTrue(match.compare(game, game))
        for key in ("board", "wonders", "minors", "start.1", "team.4", "leader.7", "seed", "sync_seed"):
            changed = copy.deepcopy(control)
            changed["observed"][key] = "different"
            self.assertIn(f"unmatched {key}", match.compare(game, changed))
        previous = copy.deepcopy([game, control])
        for arm in previous:
            del arm["inputs"]["database"]["victories"]
        self.assertIn("unverified BBG Default victory rules for control", match.compare(*previous))
        control["inputs"]["host"] = "different"
        self.assertTrue(match.compare(game, control))

    def test_domestic_amani_requires_lobby_and_database_agreement(self):
        self.request["DomesticAmani"] = True
        self.assertIn("amani_city_states = absent, expected 0", self.audit()["errors"])
        self.values["amani_city_states"] = 0
        first = self.audit()
        self.values, self.events = fixture(self.request, control=True)
        self.values["amani_city_states"] = 0
        second = self.audit(control=True)
        self.assertIn("unverified Amani policy for control", match.compare(first, second))
        for result in (first, second):
            result["inputs"]["database"]["amani_policy"] = "domestic"
        self.assertFalse(match.compare(first, second))
        self.assertEqual(match.paired_report(first, second)["amani_policy"], "domestic")
        second["observed"]["amani_city_states"] = "1"
        self.assertIn("unverified Amani policy for control", match.compare(first, second))
        del self.request["DomesticAmani"]
        self.assertIn("amani_city_states = 0, expected 1", self.audit(control=True)["errors"])

    def test_pair_requires_both_archived_grids(self):
        game = self.audit()
        self.values, self.events = fixture(self.request, control=True)
        other = self.audit(control=True)
        for arm in (game, other):
            arm["requested"]["CaptureGrid"] = True
        self.assertIn("unmatched opening grid", match.compare(game, other))
        game["opening"] = {"sha256": "a" * 64}
        other["opening"] = {"sha256": "b" * 64}
        self.assertIn("unmatched opening grid", match.compare(game, other))
        other["opening"] = game["opening"]
        self.assertFalse(match.compare(game, other))

    def test_withhold_paired_outcomes_when_conduct_requires_review(self):
        intervention = self.audit()
        self.values, self.events = fixture(self.request, control=True)
        control = self.audit(control=True)
        self.assertIsNone(match.paired_report(intervention, control)["outcomes"])
        for game in (intervention, control):
            game["conduct"] = dict(review=[], incomplete=[])
        self.assertEqual(len(match.paired_report(intervention, control)["outcomes"]), 2)
        control["conduct"]["review"] = ["started a prohibited emergency"]
        pair = match.paired_report(intervention, control)
        self.assertEqual(pair["conduct_review"], ["control"])
        self.assertIsNone(pair["outcomes"])
        self.assertIsNotNone(control["outcome"])

    def test_housing_exception_needs_the_original_capital(self):
        self.values["water.0"] = "false"
        self.assertTrue(self.audit(review="CPLREVIEW complete\nCPLHOME 2 0 4,8 6 7")["technical_review"])
        result = self.audit(review="CPLREVIEW complete\nCPLHOME 2 0 3,8 6 7")
        self.assertFalse(result["technical_review"])

    def test_reject_missing_or_drifted_game_configuration(self):
        for key in list(self.values):
            if key.startswith(("rings.", "minor.", "water.", "continent.")) or key in ("spacing", "minors"):
                continue
            with self.subTest(key=key):
                before = self.values.pop(key)
                self.assertTrue(self.audit()["errors"])
                self.values[key] = before
        self.values["stock_modifiers"] = 1
        self.assertIsNone(self.audit()["outcome"])

    def test_reject_technical_remap_grounds(self):
        for key, value in (("minor.3", 6), ("spacing", 9), ("water.1", "false"), ("rings.2", "false")):
            before = self.values[key]
            self.values[key] = value
            self.assertTrue(self.audit()["technical_review"])
            self.assertIsNone(self.audit()["outcome"])
            self.values[key] = before
        self.values.update({f"continent.{i}": 1 for i in range(8)})
        self.assertEqual(len(self.audit()["technical_review"]), 2)
        self.values["placement"] = "false"
        self.assertTrue(self.audit()["errors"])

    def test_invalid_handover_roster_or_build(self):
        for index, field, value in ((0, "city_states", 10), (0, "players", 6), (0, "modes", ["GAMEMODE_HEROES"]),
                                    (0, "victories", {}), (0, "rival_mods", [RHAI]), (0, "map", "Pangaea.lua"),
                                    (1, "ai_fix_build", "other"), (1, "ai_fix_seats", "3,4,5,6"),
                                    (1, "started", False), (1, "observe", 1), (1, "ai_fix_trial", False),
                                    (3, "team", -1), (3, "victory_type", "VICTORY_TRADITIONAL_DOMINATION")):
            with self.subTest(field=field):
                before = self.events[index][field]
                self.events[index][field] = value
                self.assertIsNone(self.audit()["outcome"])
                self.events[index][field] = before
        self.events[2]["majors"][1].pop("fix_job")
        self.assertTrue(self.audit()["errors"])
        self.values, self.events = fixture(self.request, control=True)
        self.events[2]["majors"][4]["fix"] = "swing"
        self.assertTrue(self.audit(control=True)["errors"])

    def test_early_stops_cannot_win(self):
        self.assertIsNone(self.audit("the game ended by itself (-11)")["outcome"])
        self.events.pop()
        self.assertTrue(self.audit("turn 251")["errors"])
        result = self.audit("turn 4", 3)
        self.assertFalse(result["errors"])
        self.assertIsNone(result["outcome"])
        (self.path / "Database.log").write_text("[0] [Gameplay] ERROR: database rejected")
        self.assertTrue(self.audit("turn 4", 3)["errors"])

    def test_only_the_private_major_difficulty_effects_are_removed(self):
        conn = sqlite3.connect(":memory:")
        self.addCleanup(conn.close)
        conn.executescript("CREATE TABLE TraitModifiers (TraitType TEXT, ModifierId TEXT);"
                           "CREATE TABLE GlobalParameters (Name TEXT, Value TEXT);")
        major = "TRAIT_LEADER_MAJOR_CIV"
        keep = [(major, "ORDINARY"), ("TRAIT_LEADER_MINOR_CIV", match.STOCK[0])]
        conn.executemany("INSERT INTO TraitModifiers VALUES (?,?)", [(major, x) for x in match.STOCK] + keep)
        conn.execute('CREATE TABLE EmergencyAlliances(EmergencyType, "Trigger", MemberRequirementSet)')
        conn.executescript(match.UNASSISTED)
        self.assertEqual(conn.execute("SELECT * FROM TraitModifiers").fetchall(), keep)
        self.assertEqual(conn.execute("SELECT * FROM GlobalParameters").fetchone(), ("CIVVIS_CPL_UNASSISTED", "1"))

    def test_lobby_and_manifest_must_both_select_default_victories(self):
        for key in ("VictoryMasterSlider", "BBGVictorySpeedSlider"):
            self.assertEqual(self.request["GameValues"][key], 5)
            self.values["game." + key] = "1"
            self.assertTrue(any(key in msg for msg in self.audit()["errors"]))
            self.values["game." + key] = "5"

    def test_host_database_rejects_a_fair_marker_without_disabled_effects(self):
        from test_civ6_cpl_victory import install
        path = self.path / "DebugGameplay.sqlite"
        db = sqlite3.connect(path)
        self.addCleanup(db.close)
        db.executescript("""
            CREATE TABLE GlobalParameters(Name, Value);
            INSERT INTO GlobalParameters VALUES ('CIVVIS_NO_AI_BONUSES','1'),('CIVVIS_CPL_UNASSISTED','1');
            CREATE TABLE TraitModifiers(TraitType, ModifierId);
            CREATE TABLE Requirements(RequirementId, RequirementType, Inverse);
            CREATE TABLE RequirementSets(RequirementSetId, RequirementSetType);
            CREATE TABLE RequirementSetRequirements(RequirementSetId, RequirementId);
            INSERT INTO Requirements VALUES (1,'REQUIREMENT_PLAYER_IS_HUMAN',0),(2,'REQUIREMENT_PLAYER_IS_HUMAN',1);
            INSERT INTO RequirementSets VALUES ('CIVVIS_NOBODY','REQUIREMENTSET_TEST_ALL');
            INSERT INTO RequirementSetRequirements VALUES ('CIVVIS_NOBODY',1),('CIVVIS_NOBODY',2);
            CREATE TABLE Modifiers(ModifierId, SubjectRequirementSetId);
            CREATE TABLE Hill_CutOffYieldValues(YieldType, Amount);
            INSERT INTO Hill_CutOffYieldValues VALUES ('YIELD_FOOD',2),('YIELD_PRODUCTION',2),
                ('YIELD_SCIENCE',0),('YIELD_GOLD',0),('YIELD_CULTURE',0),('YIELD_FAITH',0);
            CREATE TABLE Civilizations(CivilizationType, StartingCivilizationLevelType);
            CREATE TABLE CivilizationLeaders(LeaderType, CivilizationType);
            CREATE TABLE StartBiasTerrains(CivilizationType, TerrainType, Tier);
            CREATE TABLE MajorStartingUnits(Era, AiOnly, MinDifficulty);
            INSERT INTO MajorStartingUnits VALUES ('ERA_ANCIENT', 1, 'DIFFICULTY_KING');
            CREATE TABLE Features(FeatureType, NaturalWonder);
            CREATE TABLE Resources(ResourceType);
            CREATE TABLE DealItems(DealItemType,AllowDurationTrade);
            CREATE TABLE Governors(GovernorType,AssignCityState);
            INSERT INTO Governors VALUES ('GOVERNOR_THE_AMBASSADOR',1), ('GOVERNOR_IBRAHIM',1),
                                         ('GOVERNOR_LIME_TEO_OWL_EMISSARY',1);
            INSERT INTO DealItems VALUES ('DEAL_ITEM_GOLD',1);
        """)
        db.execute('CREATE TABLE EmergencyAlliances(EmergencyType, "Trigger", MemberRequirementSet)')
        db.executemany("INSERT INTO EmergencyAlliances VALUES (?, 'EMERGENCY_TRIGGER_WORLD_CONGRESS', 'MEMBERS')",
                       [("EMERGENCY_" + key,) for key in match.cpl_conduct.COMPETITIONS | match.cpl_conduct.MISSIONS])
        db.executescript(match.cpl_conduct.block_missions(match.rival_fair.NEVER))
        for civ in set(match.cpl_draft.CIVILIZATIONS.values()):
            db.execute("INSERT INTO Civilizations VALUES (?,'CIVILIZATION_LEVEL_FULL_CIV')", (civ,))
        for name, civ in match.cpl_draft.CIVILIZATIONS.items():
            db.execute("INSERT INTO CivilizationLeaders VALUES (?,?)", (name, civ))
        for civ in {match.cpl_draft.CIVILIZATIONS[name] for name in match.cpl_draft.COASTAL}:
            db.execute("INSERT INTO StartBiasTerrains VALUES (?,'TERRAIN_COAST',1)", (civ,))
        wonders = [f"FEATURE_{i}" for i in range(51)] + PRESET["Game"]["EXCLUDE_NATURAL_WONDERS"]
        db.executemany("INSERT INTO Features VALUES (?,1)", [(name,) for name in wonders])
        resources = Path(__file__).resolve().parents[1] / "mods/cpl-practice/resources.json"
        db.executemany("INSERT INTO Resources VALUES (?)",
                       [("RESOURCE_" + key.upper(),) for key in json.loads(resources.read_text())])
        db.execute("INSERT INTO Modifiers VALUES (?,?)", (match.rival_fair.bonuses("rhai-5")[0], "CIVVIS_NOBODY"))
        install(db)
        db.commit()
        self.assertEqual(match.database(path)["rhai_disabled"], 1)
        stock = self.path / "stock.sqlite"
        stock.write_bytes(path.read_bytes())
        with self.assertRaises(ValueError):
            match.database(stock, stock=True)
        with sqlite3.connect(stock) as baseline:
            baseline.execute("DELETE FROM GlobalParameters WHERE Name=?", (match.rival_fair.MARK,))
            baseline.commit()
            with self.assertRaisesRegex(ValueError, "RHAI effects"):
                match.database(stock, stock=True)
            baseline.execute("DELETE FROM Modifiers")
            baseline.commit()
            receipt = match.database(stock, stock=True)
            self.assertEqual((receipt["base_ai"], receipt["rhai_disabled"]), ("stock", 0))
            with self.assertRaises(ValueError):
                match.database(stock)
            baseline.execute("UPDATE Resources SET ResourceType='RESOURCE_P0K_FIGS' WHERE ResourceType='RESOURCE_P0K_OPAL'")
            baseline.commit()
            with self.assertRaisesRegex(ValueError, "BBG Expanded resource"):
                match.database(stock, stock=True)
            baseline.execute("DELETE FROM CivilizationLeaders WHERE LeaderType='LEADER_JULIUS_CAESAR'")
            baseline.commit()
            with self.assertRaisesRegex(ValueError, "Julius Caesar"):
                match.database(stock, stock=True)
            baseline.execute("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV',?)", (match.STOCK[0],))
            baseline.commit()
            with self.assertRaisesRegex(ValueError, "stock difficulty"):
                match.database(stock, stock=True)
        self.assertEqual(match.database(path)["victories"]["profile"], "bbg_default")
        for sql in ("UPDATE Resolutions SET EarliestEra='ERA_MODERN'",
                    "DELETE FROM EmergencyAlliances WHERE EmergencyType='EMERGENCY_SEND_AID'",
                    "UPDATE EmergencyAlliances SET MemberRequirementSet='OPEN' WHERE EmergencyType='EMERGENCY_MILITARY'",
                    "UPDATE EmergencyAlliances SET MemberRequirementSet='CIVVIS_NOBODY' WHERE EmergencyType='EMERGENCY_WORLDS_FAIR'",
                    "UPDATE CivilizationLeaders SET CivilizationType='CIVILIZATION_ROME' WHERE LeaderType='LEADER_THEODORA'",
                    "DELETE FROM CivilizationLeaders WHERE LeaderType='LEADER_THEODORA'",
                    "DELETE FROM StartBiasTerrains WHERE CivilizationType='CIVILIZATION_PHOENICIA'",
                    "UPDATE Modifiers SET SubjectRequirementSetId = NULL",
                    "DELETE FROM RequirementSetRequirements WHERE RequirementId = 1",
                    "UPDATE RequirementSets SET RequirementSetType = 'REQUIREMENTSET_TEST_ANY'",
                    "UPDATE GlobalParameters SET Value = '0'",
                    "UPDATE Hill_CutOffYieldValues SET Amount = 1",
                    "UPDATE MajorStartingUnits SET MinDifficulty='DIFFICULTY_PRINCE'",
                    "DELETE FROM Features WHERE FeatureType='FEATURE_NAMIB'",
                    "DELETE FROM Resources", "DROP TABLE Modifiers",
                    "INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV','HIGH_DIFFICULTY_GOLD_SCALING')"):
            with self.subTest(sql=sql):
                backup = self.path / "changed.sqlite"
                backup.write_bytes(path.read_bytes())
                with sqlite3.connect(backup) as changed:
                    changed.execute(sql)
                changed.close()
                with self.assertRaises((ValueError, sqlite3.Error)):
                    match.database(backup)

    def test_rendering_exception_keeps_every_other_action(self):
        info = self.path / "BetterBalancedGameExpanded" / "BBGExpanded.modinfo"
        info.parent.mkdir()
        art = '<UpdateArt id="art"><File>Art</File></UpdateArt>'
        gameplay = '<UpdateDatabase id="data"><File>rules.sql</File></UpdateDatabase>'
        info.write_text(f"<Mod><FrontEndActions>{art * 16}{gameplay}</FrontEndActions>"
                        f"<InGameActions>{art * 20}{gameplay}<AddGameplayScripts/></InGameActions></Mod>")
        match.headless_expansion(self.path)
        tree = ET.parse(info)
        self.assertEqual(len(tree.findall(".//UpdateArt")), 0)
        self.assertEqual([r.text for r in tree.findall(".//UpdateDatabase/File")], ["rules.sql"] * 2)
        self.assertIsNotNone(tree.find("./InGameActions/AddGameplayScripts"))
        with self.assertRaises(ValueError):
            match.headless_expansion(self.path)

    def test_select_and_verify_the_complete_draft_on_both_sides(self):
        selected, draft = match.choose("9")
        self.assertEqual(selected, "east_west")
        self.assertEqual(set(match.MAPS), set(match.cpl_draft.MAPS))
        self.assertEqual(match.TEAMS, tuple(t - 1 for t in match.cpl_remap.TEAMS))
        for control in (True, False):
            with patch.object(match.cpl, "preset", return_value=PRESET):
                game = match.Match(1, "matchA", selected, 4, control, draft)
            self.assertEqual(game.controller_config()["DraftLeaders"], draft["seats"])
            self.assertEqual(game.setup["MapScript"], "pangaea_ultima.lua")
            values, _ = fixture(game.setup, control)
            actual = {key: match.value_text(value) for key, value in values.items()}
            actual["grid"] = "v1"
            for slot, leader in enumerate(draft["seats"]):
                actual[f"leader.{slot}"] = leader
            self.assertEqual(game.setup["RhaiBalance"], match.cpl_rhai.PROFILE)
            self.assertTrue(match.validate_settings(game.setup, actual, control))
            actual.update(rhai_balance=match.cpl_rhai.PROFILE, fuel_penalty="20", min_war_turns="10")
            self.assertEqual(match.validate_settings(game.setup, actual, control), [])
            for key, old in (("fuel_penalty", "15"), ("min_war_turns", "15"), ("rhai_balance", "obsolete")):
                self.assertTrue(match.validate_settings(game.setup, {**actual, key: old}, control))
            actual["leader.6"] = actual["leader.4"]
            self.assertIn("leader.6", match.validate_settings(game.setup, actual, control)[0])
        with self.assertRaises(ValueError):
            match.setup("matchA", "lakes", PRESET, draft)

    @unittest.skipIf(LuaRuntime is None, "needs lupa")
    def test_menu_supplies_conditional_dlc_fields_to_every_seat(self):
        selected, draft = match.choose("round1game1")
        self.assertIn("LEADER_THEODORA", draft["seats"])
        cfg = match.setup("startA", selected, PRESET, draft)
        lua = LuaRuntime(unpack_returned_tuples=True)
        lua.execute("""
            local function noop() end
            local function interface(t) return setmetatable(t, {__index=function() return noop end}) end
            GameConfiguration = interface({GetHiddenPlayerCount=function() return 0 end})
            MapConfiguration = interface({GetMapSize=function() return 1 end})
            GameInfo = { Maps = { {DefaultPlayers=8} } }
            Automation = {Log=noop, GetLocalParameter=function() return 0 end}
            Modding = {GetLastLoadError=noop}
            ContextPtr = {SetShowHandler=function(_,fn) show=fn end,
                          SetUpdate=function(_,fn) tick=fn end, ClearUpdate=noop}
            OnShow = noop
            Network = {HostGame=function() hosted=true end}
            ServerType, PlayerConfigurations = {}, {}
            for slot=0,7 do
                PlayerConfigurations[slot] = {
                    SetTeam=function(s,t) s.team=t end,
                    SetLeaderName=function(s,n) s.name=n end,
                    SetLeaderTypeName=function(s,t) s.leader=t end,
                    SetValue=function(s,k,v) s[k]=v end
                }
            end
            DB = {MakeHash=noop, ConfigurationQuery=function(q,domain)
                assert(domain=="Players:Expansion2_Players")
                return choices
            end}
        """)
        labels = [dict(LeaderType=leader, LeaderName=f"label{i}") for i, leader in enumerate(draft["seats"])]
        lua.execute("choices = " + match.install.lua_value(labels))
        lua.execute(match.lab.MENU % match.install.lua_value(cfg))
        lua.execute("show() tick(1.1)")
        self.assertTrue(lua.globals().hosted)
        domain = "Players:Expansion2_Players"
        for slot, leader in enumerate(draft["seats"]):
            seat = lua.globals().PlayerConfigurations[slot]
            self.assertEqual((seat.team, seat.name, seat.leader), (match.TEAMS[slot], f"label{slot}", leader))
            self.assertEqual(seat.LEADER_DOMAIN, domain)
            self.assertEqual(seat.LEADER_VALUE_DOMAIN, domain)
            self.assertEqual(seat.LEADER_VALUES, ",".join(f"{domain}::{l}" for l in draft["seats"]))
        lua.execute("hosted=nil choices={} show() tick(1.1)")
        self.assertIsNone(lua.globals().hosted)

    def test_draft_reuse_and_history(self):
        first = match.choose("roll1", seed="fixture")
        self.assertEqual(first, match.choose("roll2", seed="fixture"))
        path = self.path / "draft.json"
        path.write_text(json.dumps(first[1]))
        self.assertEqual(first, match.choose("roll3", path=path))
        self.assertEqual(match.choose("probe", "lakes"), ("lakes", None))
        history = self.path / "history.json"
        history.write_text(json.dumps([[match.choose("0")[1], match.choose("1")[1]]]))
        selected, draft = match.choose("round2", history=history)
        self.assertNotIn(selected, draft["automatic"]["maps"])
        self.assertEqual(len(draft["automatic"]["leaders"]), 8)
        with self.assertRaises(ValueError):
            match.choose("roll4", path=path, history=history)
        with self.assertRaises(ValueError):
            match.choose("roll4", "east_west", history=history)

    def test_technical_reviews_precede_the_private_vote(self):
        result = self.audit()
        self.assertEqual(result["format"], "private-map-probe")
        self.assertEqual(result["practice_vote"]["state"]["unused"], [1, 2])
        for report in ("", "CPLLOSS 10 7\nCPLREVIEW complete"):
            result = self.audit(review=report)
            self.assertIsNone(result["outcome"])
            self.assertNotIn("practice_vote", result)
            self.assertTrue(result["technical_review"])
        self.values["expansion.3"] = "review"
        result = self.audit()
        self.assertIsNone(result["outcome"])
        self.assertIn("slot 3", result["technical_review"][0])

    def test_nine_maps_share_the_profile_and_east_west_has_its_own_spawns(self):
        self.assertEqual(len(match.MAPS), 9)
        for key in match.MAPS:
            cfg = match.setup("matchA", key, PRESET)
            self.assertEqual(cfg["MapValues"]["BBM_Team_Spawn"], int(key == "east_west"))
            self.assertEqual(cfg["MapValues"]["BBSRidge"], 1)
            self.assertEqual(cfg["GameValues"]["MPH_OFFICIAL_GAME"], False)
            self.assertEqual(cfg["Teams"], (0, 1, 1, 0, 1, 0, 0, 1))
            self.assertEqual(cfg["GameSeed"], self.request["GameSeed"])
        with patch.object(match.cpl, "preset", return_value=PRESET):
            game = match.Match(1, "matchA", "lakes", 4, False)
        self.assertNotIn("MaxTurns", game.controller_config())
        self.assertEqual(game.controller_config()["FiraxisSelfPlayTurns"], 250)


if __name__ == "__main__":
    unittest.main()
