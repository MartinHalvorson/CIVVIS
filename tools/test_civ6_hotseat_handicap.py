"""Round-trip the native Hot Seat agent handicap from CLI to mod and save."""
import argparse
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch
from xml.etree import ElementTree

import civ6_hotseat as hotseat
from civ6_control import install
from test_civ6_hotseat import game_args


class HandicapTest(unittest.TestCase):
    def test_cli_and_config_keep_lobby_difficulty_separate(self):
        with patch.object(hotseat, "run", return_value=0) as run, \
                patch.object(hotseat, "read_current", return_value=None):
            self.assertEqual(hotseat.main(["--agents", "holy,jack", "--firaxis-seats", "1",
                                          "--difficulty", "DIFFICULTY_KING",
                                          "--agent-cheat-level", "4,0"]), 0)
        args = run.call_args.args[0]
        config = hotseat.hotseat_config(args, Path("/tmp/hs"), Path("/tmp/hs/orders.sqlite"))
        self.assertEqual(config["HotseatSeats"], [1, 2])
        self.assertEqual(config["PlayerDifficulty"], "DIFFICULTY_KING")
        self.assertEqual(config["HotseatAgentCheatLevels"], {"1": 4})
        self.assertTrue(config["HotseatAgentCheatNewGame"])
        self.assertEqual(hotseat.settings_from_config(config)["agent_cheat_level"], [4, 0])
        self.assertEqual(hotseat.table_settings(args, {})["agent_cheat_level"], [4, 0])

    def test_zero_no_effect_and_unattended_includes_seat_zero(self):
        self.assertEqual(hotseat.seat_cheat_levels(game_args(), [1, 2]), {})
        self.assertEqual(hotseat.seat_cheat_levels(game_args(agent_cheat_level=[0]), [1, 2]), {})
        self.assertEqual(hotseat.seat_cheat_levels(game_args(agent_cheat_level=[4]), [0, 1]),
                         {"0": 4, "1": 4})
        with self.assertRaisesRegex(ValueError, "CIVVIS seat order"):
            hotseat.seat_cheat_levels(game_args(agent_cheat_level=[4, 0, 1]), [1, 2])
        for value in ("-1", "5", "4,,0", "deity"):
            with self.subTest(value=value), self.assertRaises(argparse.ArgumentTypeError):
                hotseat.read_agent_cheat_levels(value)

    def test_reload_keeps_its_own_level_and_cannot_grant_a_new_package(self):
        args = game_args(agent_cheat_level=[0], players=2)
        record = hotseat.table_settings(game_args(agent_cheat_level=[4], players=2), {})
        with patch.object(hotseat, "save_run", return_value=Path("/tmp/hs")), \
                patch.object(hotseat, "run_settings", return_value=record):
            notes, ok = hotseat.restore_resumed(args, {"agent_cheat_level"}, Path("x.Civ6Save"))
        self.assertTrue(ok)
        self.assertEqual(args.agent_cheat_level, [4])
        self.assertIn("save decides", " ".join(notes))
        args.resume_save = Path("x.Civ6Save")
        config = hotseat.hotseat_config(args, Path("/tmp/hs"), Path("/tmp/hs/orders.sqlite"))
        self.assertEqual(config["HotseatAgentCheatLevels"], {"1": 4})
        self.assertFalse(config["HotseatAgentCheatNewGame"])

    def test_enabled_mod_lists_both_actions_and_stock_does_not(self):
        for enabled in (False, True):
            with self.subTest(enabled=enabled), tempfile.TemporaryDirectory() as temp:
                path = Path(temp)
                args = game_args(players=2, agent_cheat_level=[4 if enabled else 0])
                config = hotseat.hotseat_config(args, path, path / "orders.sqlite")
                install._write_mod(path, config)
                tree = ElementTree.parse(path / "CivvisControl.modinfo")
                for action, extension in (("AddGameplayScripts", "lua"), ("UpdateDatabase", "sql")):
                    filename = f"CivvisHotseatHandicap.{extension}"
                    self.assertEqual((path / filename).is_file(), enabled)
                    listed = [entry.text for entry in tree.findall("./Files/File")]
                    actions = [entry.text for entry in tree.findall(f"./InGameActions/{action}/File")]
                    self.assertEqual(filename in listed, enabled)
                    self.assertEqual(filename in actions, enabled)
                if enabled:
                    code = (path / "CivvisHotseatHandicap.lua").read_text()
                    self.assertIn('HotseatAgentCheatLevels = { ["1"] = 4 }', code)


class HandicapSQLTest(unittest.TestCase):
    def test_native_modifiers_match_the_ladder_and_leave_stock_untouched(self):
        db = sqlite3.connect(":memory:")
        db.executescript("""
            CREATE TABLE TraitModifiers (TraitType, ModifierId);
            CREATE TABLE Modifiers (ModifierId PRIMARY KEY, ModifierType,
               RunOnce, Permanent, OwnerRequirementSetId, SubjectRequirementSetId);
            CREATE TABLE ModifierArguments (ModifierId, Name, Type, Value TEXT, Extra, SecondExtra,
                PRIMARY KEY (ModifierId, Name));
            CREATE TABLE ModifierStrings (ModifierId, Context, Text);
        """)
        yields = ["science", "culture", "faith", "production", "gold"]
        traits = [f"HIGH_DIFFICULTY_{kind.upper()}_SCALING" for kind in yields]
        traits += ["HIGH_DIFFICULTY_COMBAT_SCALING", "HIGH_DIFFICULTY_UNIT_XP_SCALING",
                   "HIGH_DIFFICULTY_FREE_TECH_BOOSTS"]
        # The civic boost has a definition but its trait link was removed.
        unlinked = "HIGH_DIFFICULTY_FREE_CIVIC_BOOSTS"
        builder, settler = "FERTILITY_RITES_BUILDER_MODIFIER", "RELIGIOUS_SETTLEMENTS_SETTLER_MODIFIER"
        for id_ in traits + [unlinked, builder, settler]:
            opening = id_ in (builder, settler)
            db.execute("INSERT INTO Modifiers VALUES (?, 'STOCK', ?, ?, ?, ?)",
                       (id_, opening, opening, None if opening else "AI", "CITY" if opening else None))
            db.execute("INSERT INTO ModifierArguments VALUES (?, 'Amount', 'StockScale', 1, 1, NULL)",
                       (id_,))
        db.executemany("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', ?)",
                       ((id_,) for id_ in traits))
        db.execute("INSERT INTO ModifierStrings VALUES (?, 'Preview', 'DIFFICULTY')",
                   ("HIGH_DIFFICULTY_COMBAT_SCALING",))
        db.executescript((install.MOD_SOURCE / "CivvisHotseatHandicap.sql").read_text())
        ladders = json.loads((Path(hotseat.HERE).parent / "data/difficulties.json").read_text())
        for level, rung in enumerate(("king", "emperor", "immortal", "deity"), 1):
            spec = ladders[rung]
            prefix = f"CIVVIS_HANDICAP_{level}_"
            amounts = {id_[len(prefix):]: int(value) for id_, value in db.execute(
                "SELECT ModifierId, Value FROM ModifierArguments WHERE Name = 'Amount' "
                "AND ModifierId LIKE ? AND Type = 'ARGTYPE_IDENTITY'", (prefix + "%",))}
            want = {id_: spec["ai_yield_pct"][kind] for id_, kind in zip(traits, yields)}
            want.update({traits[5]: spec["ai_combat_strength"], traits[6]: spec["ai_xp_pct"],
                         traits[7]: spec["ai_era_boosts"], builder: spec["ai_bonus_units"]["builder"]})
            if spec["ai_bonus_units"].get("settler"):
                want[settler] = spec["ai_bonus_units"]["settler"]
            self.assertEqual(amounts, want)
            self.assertEqual(db.execute("SELECT OwnerRequirementSetId, SubjectRequirementSetId "
                                        "FROM Modifiers WHERE ModifierId = ?", (prefix + builder,)
                                        ).fetchone(), (None, "CITY"))
        self.assertEqual(db.execute("SELECT count(*) FROM TraitModifiers").fetchone(), (len(traits),))
        self.assertEqual(db.execute("SELECT count(*) FROM ModifierStrings").fetchone(), (5,))
        self.assertEqual(db.execute("SELECT OwnerRequirementSetId FROM Modifiers "
                                    "WHERE ModifierId = ?", (traits[0],)).fetchone(), ("AI",))


if __name__ == "__main__":
    unittest.main()
