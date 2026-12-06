"""CIVVIS_VICTORIES_OFF: victory types the host policy switches off at setup.

Operator 2026-11-19 ~00:53Z: "tilt harder towards science and culture wins
please. we can turn off diplo in the games". The Create Game screen reads the
configuration database, so the installed CivvisControlConfig.xml carries one
`Victories` update per named type (`EnabledByDefault = 0`), which the shipped
`VictoryUpdates` query honours when the ruleset is chosen.
"""
from __future__ import annotations

import contextlib
import io
import sqlite3
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parent))

from civ6_control import install  # noqa: E402
import civ6_play  # noqa: E402


class Defaults(SimpleNamespace):
    def __getattr__(self, name):
        return None


def config(**changes):
    return civ6_play.build_config(
        Defaults(tag="t", game_mode=[], dialogue_seconds=0.25, difficulty="DIFFICULTY_DEITY",
                 map_size="MAPSIZE_SMALL", speed="GAMESPEED_ONLINE", map="Continents.lua",
                 leader="LEADER_ALEXANDER", **changes))


def installed_xml(cfg: dict) -> str:
    with tempfile.TemporaryDirectory() as tmp:
        install._write_mod(Path(tmp), dict(cfg))
        return (Path(tmp) / "CivvisControlConfig.xml").read_text()


class VictoriesOff(unittest.TestCase):
    def test_the_policy_names_victory_types_in_the_shipped_order(self):
        self.assertEqual(civ6_play.parse_victories_off(None), [])
        self.assertEqual(civ6_play.parse_victories_off(""), [])
        self.assertEqual(civ6_play.parse_victories_off(" victory_diplomatic "), ["VICTORY_DIPLOMATIC"])
        self.assertEqual(civ6_play.parse_victories_off("VICTORY_SCORE,VICTORY_DIPLOMATIC"),
                         ["VICTORY_DIPLOMATIC", "VICTORY_SCORE"])
        with contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(civ6_play.parse_victories_off("VICTORY_DIPLOMACY,VICTORY_DIPLOMATIC"),
                             ["VICTORY_DIPLOMATIC"])
        self.assertIn("VICTORY_DIPLOMACY", out.getvalue())

    def test_a_named_type_is_not_enabled_by_default_in_the_installed_setup(self):
        cfg = config(victories_off=["VICTORY_DIPLOMATIC"])
        self.assertEqual(cfg["VictoriesOff"], ["VICTORY_DIPLOMATIC"])
        root = ET.fromstring(installed_xml(cfg))
        updates = root.findall("./Victories/Update")
        self.assertEqual(len(updates), 1)
        self.assertEqual(updates[0].find("Where").get("VictoryType"), "VICTORY_DIPLOMATIC")
        self.assertEqual(updates[0].find("Set").get("EnabledByDefault"), "0")

    def test_the_checkbox_default_reads_the_row_and_the_query_runs(self):
        # Live civvis-20261119T011552Z: EnabledByDefault alone left the box
        # ticked, because the shipped query hard-codes `1 AS DefaultValue`.
        root = ET.fromstring(installed_xml(config(victories_off=["VICTORY_DIPLOMATIC"])))
        update = root.find("./Queries/Update")
        self.assertEqual(update.find("Where").get("QueryId"), "Victories")
        sql = update.find("Set").get("SQL")
        self.assertIn("V.EnabledByDefault AS DefaultValue", sql)
        self.assertNotIn("1 AS DefaultValue", sql)
        self.assertEqual(sql, install.VICTORIES_QUERY_SQL.replace(
            "1 AS DefaultValue", "V.EnabledByDefault AS DefaultValue"))
        db = sqlite3.connect(":memory:")
        db.executescript(
            "CREATE TABLE Victories(Domain TEXT NOT NULL DEFAULT 'StandardVictories', "
            "VictoryType TEXT NOT NULL, Name TEXT NOT NULL, Description TEXT NOT NULL, Icon TEXT, "
            "Visible BOOLEAN NOT NULL DEFAULT 1, ReadOnly BOOLEAN NOT NULL DEFAULT 0, "
            "EnabledByDefault BOOLEAN NOT NULL DEFAULT 1);"
            "CREATE TABLE Rulesets(RulesetType TEXT, VictoryDomain TEXT);"
            "INSERT INTO Rulesets VALUES ('RULESET_EXPANSION_2', 'Expansion2_Victories');"
            "INSERT INTO Victories(Domain, VictoryType, Name, Description) VALUES "
            "('Expansion2_Victories', 'VICTORY_TECHNOLOGY', 'n', 'd'), "
            "('Expansion2_Victories', 'VICTORY_DIPLOMATIC', 'n', 'd');"
            "UPDATE Victories SET EnabledByDefault = 0 WHERE VictoryType = 'VICTORY_DIPLOMATIC';")
        defaults = dict(row[0:2] for row in db.execute(
            "SELECT ParameterId, DefaultValue FROM (" + sql + ")", ("RULESET_EXPANSION_2",)))
        self.assertEqual(defaults, {"VICTORY_TECHNOLOGY": 1, "VICTORY_DIPLOMATIC": 0})

    def test_no_policy_leaves_every_victory_as_shipped(self):
        cfg = config()
        self.assertEqual(cfg["VictoriesOff"], [])
        root = ET.fromstring(installed_xml(cfg))
        self.assertIsNone(root.find("./Victories"))
        self.assertIsNone(root.find("./Queries"))

    def test_a_malformed_name_is_refused_at_install(self):
        with self.assertRaises(ValueError):
            installed_xml(dict(config(), VictoriesOff=['VICTORY_X"/><Bad']))


class VictoryReadback(unittest.TestCase):
    def setUp(self):
        self.args = SimpleNamespace(
            difficulty="DIFFICULTY_DEITY", map_size="MAPSIZE_DUEL",
            speed="GAMESPEED_ONLINE", map="Pangaea.lua",
            leader="LEADER_SIMON_BOLIVAR", game_mode=[], ruleset="RULESET_EXPANSION_2",
            victories_off=["VICTORY_TECHNOLOGY", "VICTORY_CULTURE",
                           "VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"],
        )
        self.seat = {
            "kind": "seat", "difficulty": self.args.difficulty, "size": self.args.map_size,
            "speed": self.args.speed, "map": self.args.map, "leader": self.args.leader,
            "modes": [], "ruleset": self.args.ruleset, "players": 2, "city_states": 3,
            "victories": {"conquest": True, "score": True, "technology": False,
                          "culture": False, "religious": False, "diplomatic": False},
        }

    def test_deity_duel_checks_both_enabled_and_disabled_victories(self):
        self.assertEqual(civ6_play.seat_matches_requested(self.seat, self.args),
                         (True, True, True))
        for name, value in self.seat["victories"].items():
            with self.subTest(victory=name):
                seat = dict(self.seat, victories=dict(self.seat["victories"], **{name: not value}))
                self.assertEqual(civ6_play.seat_matches_requested(seat, self.args),
                                 (False, True, True))
                drift = civ6_play.victory_switch_drift(seat, self.args)
                self.assertEqual(len(drift), 1)
                self.assertIn(name.upper(), drift[0])
                self.assertEqual(civ6_play.summary_reason(
                    {"seat": seat, "configured": False, "victory_switch_drift": drift}, "stopped"),
                    "wrong_game_victories")

    def test_missing_or_non_boolean_readback_cannot_verify_a_custom_policy(self):
        missing = dict(self.seat)
        del missing["victories"]
        self.assertFalse(civ6_play.seat_matches_requested(missing, self.args)[0])
        for value in (None, 0, "false"):
            with self.subTest(value=value):
                switches = dict(self.seat["victories"], culture=value)
                self.assertFalse(civ6_play.seat_matches_requested(
                    dict(self.seat, victories=switches), self.args)[0])
        self.args.victories_off = []
        self.assertTrue(civ6_play.seat_matches_requested(missing, self.args)[0])

    def test_a_passed_list_outranks_the_policy_dealt_for_the_next_game(self):
        """The climb passes the switches it read when the attempt launched; a
        `-contN` reload must verify its own save against those, not against a
        policy a conductor has since dealt for the next game."""
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            policy.write_text("CIVVIS_VICTORIES_OFF=VICTORY_DIPLOMATIC\n")
            self.assertEqual(civ6_play.requested_victories_off(
                SimpleNamespace(victories_off=None), policy), ["VICTORY_DIPLOMATIC"])
            self.assertEqual(civ6_play.requested_victories_off(
                SimpleNamespace(victories_off=""), policy), [])
            self.assertEqual(civ6_play.requested_victories_off(
                SimpleNamespace(victories_off="victory_diplomatic,VICTORY_RELIGIOUS"), policy),
                ["VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"])
            self.assertEqual(civ6_play.requested_victories_off(
                SimpleNamespace(victories_off=["VICTORY_DIPLOMATIC", "VICTORY_TECHNOLOGY"]),
                policy), ["VICTORY_TECHNOLOGY", "VICTORY_DIPLOMATIC"])

    def test_the_flag_parses_and_defaults_to_the_policy(self):
        parse = civ6_play.build_parser().parse_args
        self.assertIsNone(parse([]).victories_off)
        self.assertEqual(parse(["--victories-off="]).victories_off, "")
        self.assertEqual(parse(["--victories-off=VICTORY_DIPLOMATIC"]).victories_off,
                         "VICTORY_DIPLOMATIC")

    def test_a_reload_with_its_own_switches_is_not_drift(self):
        """civvis-t12-20261206T055855Z-cont1: the save had every victory on."""
        event = {"victories": {name: True for name in
                               ("conquest", "culture", "diplomatic", "religious",
                                "score", "technology")}}
        args = SimpleNamespace(ruleset="RULESET_EXPANSION_2")
        args.victories_off = civ6_play.requested_victories_off(SimpleNamespace(victories_off=""))
        self.assertEqual(civ6_play.victory_switch_drift(event, args), [])
        args.victories_off = ["VICTORY_DIPLOMATIC"]
        self.assertTrue(civ6_play.victory_switch_drift(event, args))

    def test_earlier_ruleset_need_not_offer_unrequested_victories(self):
        self.args.ruleset = "RULESET_STANDARD"
        self.args.victories_off = ["VICTORY_CULTURE"]
        seat = dict(self.seat, ruleset=self.args.ruleset, victories={"culture": False})
        self.assertEqual(civ6_play.seat_matches_requested(seat, self.args), (True, True, True))


if __name__ == "__main__":
    unittest.main()
