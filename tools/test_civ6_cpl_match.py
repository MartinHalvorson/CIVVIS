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

PRESET = {
    "Game": {"BBCC_SETTING": "1", "BBCC_SETTING_YIELD": "0", "BARBS_SETTING": "-1",
             "EXCLUDE_NATURAL_WONDERS": ["FEATURE_BERMUDA_TRIANGLE", "FEATURE_MATTERHORN", "FEATURE_NAMIB"],
             "GAME_REALISM": "0", "CPL_SMARTTIMER": "0"},
    "Map": {"MAP_SIZE": "MAPSIZE_STANDARD", "world_age": "1", "BBSRidge": "1", "resources": "2", "BBSStratRes": "0"},
}
BUILD = "abc123abc123"
RHAI = match.rival_mods.REGISTRY[match.RHAI].mod_id


def fixture(request, control=False):
    settings = dict(complete="yes", bbm="true", placement="true", spacing=10, board="84x54/455",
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
                      cheat=0, leader=f"LEADER_{slot}", continent=slot // 2, minor=7, rings="true", water="true")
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

    def audit(self, ending="won on turn 122", until=250, control=False):
        lines = [f"CIVVISCPL {k}={v}" for k, v in self.values.items()]
        (self.path / "Automation.log").write_text("\n".join(lines + ["CPLACTIVE 1 0 0,1", "CPLACTIVE 2 3 3"]))
        (self.path / "events.jsonl").write_text("".join(json.dumps(row) + "\n" for row in self.events))
        result = match.audit(self.path, self.request, control, BUILD, ending, until)
        result["inputs"] = {"host": "test"}
        return result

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
        for key in ("board", "minors", "start.1", "team.4", "leader.7", "seed", "sync_seed"):
            changed = copy.deepcopy(control)
            changed["observed"][key] = "different"
            self.assertIn(f"unmatched {key}", match.compare(game, changed))
        control["inputs"]["host"] = "different"
        self.assertTrue(match.compare(game, control))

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
        conn.executescript(match.UNASSISTED)
        self.assertEqual(conn.execute("SELECT * FROM TraitModifiers").fetchall(), keep)
        self.assertEqual(conn.execute("SELECT * FROM GlobalParameters").fetchone(), ("CIVVIS_CPL_UNASSISTED", "1"))

    def test_host_database_rejects_a_fair_marker_without_disabled_effects(self):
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
            CREATE TABLE MajorStartingUnits(Era, AiOnly, MinDifficulty);
            INSERT INTO MajorStartingUnits VALUES ('ERA_ANCIENT', 1, 'DIFFICULTY_KING');
            CREATE TABLE Features(FeatureType, NaturalWonder);
            CREATE TABLE Resources(ResourceType);
        """)
        wonders = [f"FEATURE_{i}" for i in range(51)] + PRESET["Game"]["EXCLUDE_NATURAL_WONDERS"]
        db.executemany("INSERT INTO Features VALUES (?,1)", [(name,) for name in wonders])
        db.executemany("INSERT INTO Resources VALUES (?)", [(f"RESOURCE_P0K_{i}",) for i in range(6)])
        db.execute("INSERT INTO Modifiers VALUES (?,?)", (match.rival_fair.bonuses("rhai-5")[0], "CIVVIS_NOBODY"))
        db.commit()
        self.assertEqual(match.database(path)["rhai_disabled"], 1)
        for sql in ("UPDATE Modifiers SET SubjectRequirementSetId = NULL",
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
