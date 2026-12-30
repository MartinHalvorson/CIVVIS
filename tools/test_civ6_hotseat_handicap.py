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
import hotseat_options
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
        for value in ("-1", "7", "4,,0", "deity"):
            with self.subTest(value=value), self.assertRaises(argparse.ArgumentTypeError):
                hotseat_options.read_agent_cheat_levels(value)
        # The scale runs two steps past Deity: 5 is Lv 9, 6 is Lv 10.
        self.assertEqual(hotseat_options.read_agent_cheat_levels("5,6"), [5, 6])
        self.assertEqual(hotseat.seat_cheat_levels(game_args(agent_cheat_level=[5, 6]), [1, 2]),
                         {"1": 5, "2": 6})
        self.assertEqual(hotseat.TOP_CHEAT_LEVEL, 6)

    def test_a_firaxis_row_is_raised_past_its_own_difficulty(self):
        """`--firaxis-cheat-level`: the rows Civ VI's own AI plays, made Lv 9 or
        Lv 10 AIs over the Deity bonuses the game already gives them."""
        with patch.object(hotseat, "run", return_value=0) as run, \
                patch.object(hotseat, "read_current", return_value=None):
            self.assertEqual(hotseat.main(["--players", "4", "--civvis-seats", "2",
                                          "--difficulty", "DIFFICULTY_DEITY",
                                          "--firaxis-cheat-level", "5,6"]), 0)
        args = run.call_args.args[0]
        self.assertEqual(hotseat.firaxis_rows(args), [2, 3])
        config = hotseat.hotseat_config(args, Path("/tmp/hs"), Path("/tmp/hs/orders.sqlite"))
        self.assertEqual(config["HotseatSeats"], [0, 1])
        self.assertNotIn("HotseatAgentCheatLevels", config)
        self.assertEqual(config["HotseatFiraxisCheatLevels"], {"2": 5, "3": 6})
        self.assertEqual(config["HotseatFiraxisBaseLevel"], 4)
        self.assertTrue(config["HotseatAgentCheatNewGame"])
        self.assertEqual(hotseat.settings_from_config(config)["firaxis_cheat_level"], [5, 6])
        self.assertEqual(hotseat.table_settings(args, {})["firaxis_cheat_level"], [5, 6])
        # A person's table: its last `--firaxis-seats`, one level for all of them.
        person = game_args(players=4, firaxis_seats=2, difficulty="DIFFICULTY_EMPEROR",
                           firaxis_cheat_level=[6])
        self.assertEqual(hotseat.firaxis_rows(person), [2, 3])
        self.assertEqual(hotseat.firaxis_cheat_levels(person), {"2": 6, "3": 6})
        # 0 leaves a row as it is, and the installed config gives the rows
        # back in row order (an attach or a resume reads it there).
        person.firaxis_cheat_level = [0, 5]
        self.assertEqual(hotseat.firaxis_cheat_levels(person), {"3": 5})
        person.agents = ["holy"]
        kept = hotseat.hotseat_config(person, Path("/tmp/hs"), Path("/tmp/hs/orders.sqlite"))
        self.assertEqual(kept["HotseatSeats"], [1])
        self.assertEqual(hotseat.settings_from_config(kept)["firaxis_cheat_level"], [0, 5])
        self.assertEqual(hotseat.recorded_firaxis_cheat_levels(person), {"3": 5})
        person.firaxis_cheat_level = [1]
        self.assertEqual(hotseat.recorded_firaxis_cheat_levels(person), {})
        self.assertEqual([hotseat.stock_cheat_level(d) for d in (
            "DIFFICULTY_SETTLER", "DIFFICULTY_PRINCE", "DIFFICULTY_KING", "DIFFICULTY_DEITY")],
            [0, 0, 1, 4])

    def test_a_firaxis_row_can_only_be_raised(self):
        deity = game_args(players=4, firaxis_seats=1, difficulty="DIFFICULTY_DEITY",
                          firaxis_cheat_level=[4])
        with self.assertRaisesRegex(ValueError, "already plays at level 4.*use 5–6"):
            hotseat.firaxis_cheat_levels(deity)
        with self.assertRaisesRegex(ValueError, "needs a row Civ VI's own AI plays"):
            hotseat.firaxis_cheat_levels(game_args(players=3, firaxis_cheat_level=[5]))
        with self.assertRaisesRegex(ValueError, "Firaxis row order"):
            hotseat.firaxis_cheat_levels(game_args(players=4, firaxis_seats=2,
                                                   firaxis_cheat_level=[5, 6, 5]))
        self.assertEqual(hotseat.firaxis_cheat_levels(game_args(players=3)), {})
        with patch.object(hotseat, "run", return_value=0), \
                patch.object(hotseat, "read_current", return_value=None):
            self.assertEqual(hotseat.main(["--players", "4", "--civvis-seats", "2",
                                          "--difficulty", "DIFFICULTY_DEITY",
                                          "--firaxis-cheat-level", "3"]), 2)
            self.assertEqual(hotseat.main(["--manual-lobby", "--firaxis-cheat-level", "5"]), 2)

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
                    self.assertNotIn("HotseatFiraxisCheatLevels =", code)
        # Raised Firaxis rows alone install the scripts too, with their levels.
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp)
            args = game_args(players=4, civvis_seats=2, difficulty="DIFFICULTY_DEITY",
                             firaxis_cheat_level=[5])
            install._write_mod(path, hotseat.hotseat_config(args, path, path / "orders.sqlite"))
            code = (path / "CivvisHotseatHandicap.lua").read_text()
            self.assertIn('HotseatFiraxisCheatLevels = { ["2"] = 5, ["3"] = 5 }', code)
            self.assertIn("HotseatFiraxisBaseLevel = 4", code)
            self.assertTrue((path / "CivvisHotseatHandicap.sql").is_file())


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
        traits += ["HIGH_DIFFICULTY_COMBAT_SCALING", "HIGH_DIFFICULTY_UNIT_XP_SCALING"]
        # The free boosts have definitions, but both expansions delete their
        # trait links (`Expansion1_Leaders.xml:136-137`): no clone of either.
        unlinked = ["HIGH_DIFFICULTY_FREE_TECH_BOOSTS", "HIGH_DIFFICULTY_FREE_CIVIC_BOOSTS"]
        for id_ in traits + unlinked:
            db.execute("INSERT INTO Modifiers VALUES (?, 'STOCK', 0, 0, 'AI', NULL)", (id_,))
            db.execute("INSERT INTO ModifierArguments VALUES (?, 'Amount', 'StockScale', 1, 1, NULL)",
                       (id_,))
        db.executemany("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', ?)",
                       ((id_,) for id_ in traits))
        db.execute("INSERT INTO ModifierStrings VALUES (?, 'Preview', 'DIFFICULTY')",
                   ("HIGH_DIFFICULTY_COMBAT_SCALING",))
        script = (install.MOD_SOURCE / "CivvisHotseatHandicap.sql").read_text()
        db.executescript(script)
        # A combined game loads the same definitions from control and AI fix.
        tables = ("Modifiers", "ModifierArguments", "ModifierStrings")

        def definitions():
            return [db.execute(f"SELECT * FROM {table} ORDER BY 1, 2").fetchall() for table in tables]

        first = definitions()
        db.executescript(script)
        self.assertEqual(definitions(), first)
        # The game's own rungs and the two steps past Deity: one ladder, the
        # data the simulator plays by (`Rules::cheat_rung`).
        ladders = hotseat.cheat_ladder()
        self.assertEqual(hotseat.CHEAT_RUNGS[1:], ("king", "emperor", "immortal", "deity", "lv9", "lv10"))
        self.assertEqual([ladders[rung]["order"] - ladders["prince"]["order"]
                          for rung in hotseat.CHEAT_RUNGS], list(range(7)))
        self.assertEqual([ladders[rung]["name"] for rung in hotseat.CHEAT_RUNGS],
                         list(hotseat.CHEAT_PRESETS))
        for level, rung in enumerate(hotseat.CHEAT_RUNGS[1:], 1):
            spec = ladders[rung]
            prefix = f"CIVVIS_HANDICAP_{level}_"
            amounts = {id_[len(prefix):]: int(value) for id_, value in db.execute(
                "SELECT ModifierId, Value FROM ModifierArguments WHERE Name = 'Amount' "
                "AND ModifierId LIKE ? AND Type = 'ARGTYPE_IDENTITY'", (prefix + "%",))}
            want = {id_: spec["ai_yield_pct"][kind] for id_, kind in zip(traits, yields)}
            want.update({traits[5]: spec["ai_combat_strength"], traits[6]: spec["ai_xp_pct"]})
            self.assertEqual(amounts, want)
            # No stock clone is held to a computer player.
            self.assertEqual(db.execute("SELECT DISTINCT OwnerRequirementSetId FROM Modifiers "
                                        "WHERE ModifierId LIKE ?", (prefix + "%",)).fetchall(), [(None,)])
        # Prince's own step of yields, for a Single Player seat that matches Prince's AI.
        self.assertEqual({id_[len("CIVVIS_HANDICAP_0_"):]: int(value) for id_, value in db.execute(
            "SELECT ModifierId, Value FROM ModifierArguments WHERE Name = 'Amount' "
            "AND ModifierId LIKE 'CIVVIS_HANDICAP_0_%'")},
            {**{id_: ladders["prince"]["ai_yield_pct"][kind] for id_, kind in zip(traits, yields)},
             traits[5]: 0, traits[6]: ladders["prince"]["ai_xp_pct"]})
        # A raise is the difference of two levels, to the digit: what makes a
        # row Civ VI's own AI plays at `base` a level-`level` AI.
        def amounts_of(spec):
            want = {id_: spec["ai_yield_pct"][kind] for id_, kind in zip(traits, yields)}
            want.update({traits[5]: spec.get("ai_combat_strength", 0),
                         traits[6]: spec.get("ai_xp_pct", 0)})
            return want
        raises = 0
        for base in range(5):
            for level in range(base + 1, 7):
                raises += 1
                low, high = (amounts_of(ladders[hotseat.CHEAT_RUNGS[at]]) for at in (base, level))
                want = {id_: high[id_] - low[id_] for id_ in high}
                prefix = f"CIVVIS_HANDICAP_RAISE_{base}_TO_{level}_"
                amounts = {id_[len(prefix):]: int(value) for id_, value in db.execute(
                    "SELECT ModifierId, Value FROM ModifierArguments WHERE Name = 'Amount' "
                    "AND ModifierId LIKE ? AND Type = 'ARGTYPE_IDENTITY'", (prefix + "%",))}
                self.assertEqual(amounts, want, prefix)
                self.assertTrue(all(amount > 0 for amount in amounts.values()), prefix)
        self.assertEqual(raises, 20)
        raised = {id_[len("CIVVIS_HANDICAP_RAISE_4_TO_5_"):]: int(value) for id_, value in db.execute(
            "SELECT ModifierId, Value FROM ModifierArguments WHERE Name = 'Amount' "
            "AND ModifierId LIKE 'CIVVIS_HANDICAP_RAISE_4_TO_5_%'")}
        self.assertEqual(raised, {**{id_: 8 for id_ in traits[:3]}, traits[3]: 20, traits[4]: 20,
                                  traits[5]: 1, traits[6]: 10})
        # A Hot Seat human has none of Prince's own step of yields and XP, so its whole
        # level is the raise from Prince and that step.
        human, prince = (dict(db.execute(
            "SELECT replace(ModifierId, ?, ''), CAST(Value AS INTEGER) FROM ModifierArguments "
            "WHERE Name = 'Amount' AND ModifierId LIKE ?", (prefix, prefix + "%")))
            for prefix in ("CIVVIS_HANDICAP_4_", "CIVVIS_HANDICAP_RAISE_0_TO_4_"))
        self.assertEqual({id_: human[id_] - prince[id_] for id_ in human if human[id_] != prince[id_]},
                         {**{id_: 8 for id_ in traits[:3]}, traits[3]: 20, traits[4]: 20, traits[6]: 10})
        # No raise starts past Deity (the game ships no such rung).
        self.assertEqual(db.execute("SELECT count(*) FROM Modifiers WHERE ModifierId LIKE "
                                    "'CIVVIS_HANDICAP_RAISE_5%'").fetchone(), (0,))
        self.assertEqual(db.execute("SELECT count(*) FROM TraitModifiers").fetchone(), (len(traits),))
        # The stock row, and one clone of it per whole level and per raise.
        self.assertEqual(db.execute("SELECT count(*) FROM ModifierStrings").fetchone(),
                         (1 + 7 + raises,))
        self.assertEqual(db.execute("SELECT name FROM sqlite_temp_master").fetchall(), [])
        self.assertEqual(db.execute("SELECT OwnerRequirementSetId FROM Modifiers "
                                    "WHERE ModifierId = ?", (traits[0],)).fetchone(), ("AI",))

        # Standard Rules links both random boosts. A Prince AI gets one of
        # each, a Deity AI five. A raise only adds the difference.
        db.executemany("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', ?)",
                       ((id_,) for id_ in unlinked))
        db.executescript(script)
        for id_ in unlinked:
            for level in range(7):
                whole = f"CIVVIS_HANDICAP_{level}_{id_}"
                self.assertEqual(db.execute("SELECT Value FROM ModifierArguments WHERE ModifierId = ?",
                                            (whole,)).fetchone(), (str(level + 1),))
                for base in range(min(5, level)):
                    raised = f"CIVVIS_HANDICAP_RAISE_{base}_TO_{level}_{id_}"
                    self.assertEqual(db.execute("SELECT Value FROM ModifierArguments WHERE ModifierId = ?",
                                                (raised,)).fetchone(), (str(level - base),))
        standard = definitions()
        db.executescript(script)
        self.assertEqual(definitions(), standard)

    def test_rescaled_linear_handicap_follows_overhaul_mods(self):
        """Overhaul mods (e.g. Harmony in Diversity) rescale HIGH_DIFFICULTY_* LinearScaleFromDefaultHandicap."""
        db = sqlite3.connect(":memory:")
        db.executescript("""
            CREATE TABLE TraitModifiers (TraitType, ModifierId);
            CREATE TABLE Modifiers (ModifierId PRIMARY KEY, ModifierType,
               RunOnce, Permanent, OwnerRequirementSetId, SubjectRequirementSetId);
            CREATE TABLE ModifierArguments (ModifierId, Name, Type, Value TEXT, Extra, SecondExtra,
                PRIMARY KEY (ModifierId, Name));
            CREATE TABLE ModifierStrings (ModifierId, Context, Text);
        """)
        scales = {
            "HIGH_DIFFICULTY_SCIENCE_SCALING": (0, 12),
            "HIGH_DIFFICULTY_CULTURE_SCALING": (0, 12),
            "HIGH_DIFFICULTY_PRODUCTION_SCALING": (0, 12),
            "HIGH_DIFFICULTY_GOLD_SCALING": (0, 5),
            "HIGH_DIFFICULTY_FAITH_SCALING": (0, 2),
            "HIGH_DIFFICULTY_UNIT_XP_SCALING": (0, 10),
            "HIGH_DIFFICULTY_COMBAT_SCALING": (-1, 1),
        }
        for mod_id, (offset, step) in scales.items():
            db.execute("INSERT INTO Modifiers VALUES (?, 'STOCK', 0, 0, 'AI', NULL)", (mod_id,))
            db.execute("INSERT INTO ModifierArguments VALUES (?, 'Amount', 'LinearScaleFromDefaultHandicap', ?, ?, NULL)",
                       (mod_id, str(offset), str(step)))
            db.execute("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', ?)", (mod_id,))
        script = (install.MOD_SOURCE / "CivvisHotseatHandicap.sql").read_text()
        db.executescript(script)
        for mod_id, (offset, step) in scales.items():
            for level in range(7):
                got, = db.execute("SELECT CAST(Value AS INTEGER) FROM ModifierArguments WHERE ModifierId = ?",
                                  (f"CIVVIS_HANDICAP_{level}_{mod_id}",)).fetchone()
                self.assertEqual(got, offset + (level + 1) * step, (mod_id, level))
            for base in range(5):
                for level in range(base + 1, 7):
                    got, = db.execute("SELECT CAST(Value AS INTEGER) FROM ModifierArguments WHERE ModifierId = ?",
                                      (f"CIVVIS_HANDICAP_RAISE_{base}_TO_{level}_{mod_id}",)).fetchone()
                    self.assertEqual(got, (level - base) * step, (mod_id, base, level))

    def test_argtype_identity_override_is_preserved(self):
        """A balance mod flattening HIGH_DIFFICULTY_COMBAT_SCALING to ARGTYPE_IDENTITY Value='0'
        keeps 0 across all cloned levels and raises."""
        db = sqlite3.connect(":memory:")
        db.executescript("""
            CREATE TABLE TraitModifiers (TraitType, ModifierId);
            CREATE TABLE Modifiers (ModifierId PRIMARY KEY, ModifierType,
               RunOnce, Permanent, OwnerRequirementSetId, SubjectRequirementSetId);
            CREATE TABLE ModifierArguments (ModifierId, Name, Type, Value TEXT, Extra, SecondExtra,
                PRIMARY KEY (ModifierId, Name));
            CREATE TABLE ModifierStrings (ModifierId, Context, Text);
        """)
        for id_, kind, val, extra in (
            ("HIGH_DIFFICULTY_SCIENCE_SCALING", "LinearScaleFromDefaultHandicap", "0", "10"),
            ("HIGH_DIFFICULTY_COMBAT_SCALING", "ARGTYPE_IDENTITY", "0", None),
        ):
            db.execute("INSERT INTO Modifiers VALUES (?, 'STOCK', 0, 0, 'AI', NULL)", (id_,))
            db.execute("INSERT INTO ModifierArguments VALUES (?, 'Amount', ?, ?, ?, NULL)",
                       (id_, kind, val, extra))
            db.execute("INSERT INTO TraitModifiers VALUES ('TRAIT_LEADER_MAJOR_CIV', ?)", (id_,))
        db.executescript((install.MOD_SOURCE / "CivvisHotseatHandicap.sql").read_text())
        combat = {row[0]: int(row[1]) for row in db.execute(
            "SELECT ModifierId, Value FROM ModifierArguments "
            "WHERE Name = 'Amount' AND ModifierId LIKE 'CIVVIS_HANDICAP_%_HIGH_DIFFICULTY_COMBAT_SCALING'")}
        self.assertEqual(len(combat), 27)
        self.assertTrue(all(v == 0 for v in combat.values()), combat)
        deity_sci, = db.execute(
            "SELECT CAST(Value AS INTEGER) FROM ModifierArguments "
            "WHERE Name = 'Amount' AND ModifierId = 'CIVVIS_HANDICAP_4_HIGH_DIFFICULTY_SCIENCE_SCALING'"
        ).fetchone()
        self.assertEqual(deity_sci, 50)


class HandicapReadbackTest(unittest.TestCase):
    """What the bonus script did reaches the person (`hotseat_handicap`,
    relayed by CivvisControlAutoClose.lua; hotseat_handicap_relay_test.lua)."""

    def monitor(self, levels, lines):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        monitor = hotseat.Monitor(Path(temp.name), "hs", [1, 2],
                                  game_args(players=3, agents=["holy", "jack"],
                                            agent_cheat_level=levels), lines.append)
        self.addCleanup(monitor.close)
        return monitor

    def first_round(self, monitor):
        for player, turn in ((0, 1), (1, 1), (2, 1), (0, 2)):
            monitor.note_turn(player, turn)

    def test_the_summary_is_the_tested_ladder(self):
        self.assertEqual(hotseat.cheat_summary(4),
                         "Deity: +40% Science, Culture and Faith, +100% Production and Gold, "
                         "+50% unit XP, +4 Combat Strength; 4 extra Warriors, 2 Builders and "
                         "2 Settlers with its first cities")
        # The sentence joins yields the ladder must keep equal.
        self.assertEqual(hotseat.cheat_summary(5),
                         "Lv 9: +48% Science, Culture and Faith, +120% Production and Gold, "
                         "+60% unit XP, +5 Combat Strength; 5 extra Warriors, 3 Builders and "
                         "2 Settlers with its first cities")
        self.assertEqual(hotseat.cheat_summary(6),
                         "Lv 10: +56% Science, Culture and Faith, +140% Production and Gold, "
                         "+70% unit XP, +6 Combat Strength; 6 extra Warriors, 3 Builders and "
                         "3 Settlers with its first cities")
        ladders = hotseat.cheat_ladder()
        for level, name in enumerate(hotseat.CHEAT_PRESETS[1:], 1):
            pct = ladders[hotseat.CHEAT_RUNGS[level]]["ai_yield_pct"]
            self.assertEqual(pct["science"], pct["culture"])
            self.assertEqual(pct["science"], pct["faith"])
            self.assertEqual(pct["production"], pct["gold"])
            self.assertTrue(hotseat.cheat_summary(level).startswith(f"{name}: +{pct['science']}%"))
        with tempfile.TemporaryDirectory() as temp, \
                patch.object(hotseat, "HERE", Path(temp) / "tools"):
            self.assertEqual(hotseat.cheat_summary(2), "Emperor")

    def test_each_seat_is_said_once_in_the_persons_words(self):
        lines = []
        monitor = self.monitor([4, 1], lines)
        for event in (
                {"player": 1, "status": "applied", "level": 4, "attachments": 9},
                {"player": 1, "status": "warriors", "added": 4, "pending": 0},
                {"player": 2, "status": "applied", "level": 1, "attachments": 8},
                {"player": 2, "status": "warriors", "added": 0, "pending": 1},
                {"player": 2, "status": "warriors", "added": 1, "pending": 0}):
            monitor.on_base({"kind": "hotseat_handicap", **event})
        self.assertEqual(lines[0], "CIVVIS LeapOfFaith (seat 1): AI bonuses on (9 effects), "
                                   + hotseat.cheat_summary(4))
        self.assertEqual(lines[1], "CIVVIS LeapOfFaith (seat 1): 4 extra Warriors placed")
        self.assertTrue(lines[2].startswith("CIVVIS JackOfAllTrades (seat 2): AI bonuses on (8 effects), King: +16%"),
                        lines[2])
        self.assertEqual(lines[3:], ["CIVVIS JackOfAllTrades (seat 2): 1 more once it has a capital",
                                     "CIVVIS JackOfAllTrades (seat 2): 1 extra Warrior placed"])
        self.first_round(monitor)
        self.assertFalse([line for line in lines if "said nothing" in line])

    def test_awaiting_space_is_not_a_failed_handicap(self):
        lines = []
        monitor = self.monitor([4, 1], lines)
        monitor.on_base({"kind": "hotseat_handicap", "player": 1, "status": "city_pending",
                         "city": 2, "settlers": 0, "builders": 1})
        self.assertEqual(lines, ["CIVVIS LeapOfFaith (seat 1): city 2 is waiting for room "
                                 "(0 Settler, 1 Builder)"])

    def test_a_raised_firaxis_row_is_said_as_civ_vis_own_ai(self):
        lines = []
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        monitor = hotseat.Monitor(Path(temp.name), "hs", [0, 1],
                                  game_args(players=4, civvis_seats=2,
                                            difficulty="DIFFICULTY_DEITY",
                                            firaxis_cheat_level=[5, 6]), lines.append)
        self.addCleanup(monitor.close)
        self.assertEqual(monitor.firaxis_rows, [2, 3])
        monitor.on_base({"kind": "hotseat_handicap", "player": 2, "status": "applied",
                         "level": 5, "base": 4, "attachments": 8})
        monitor.on_base({"kind": "hotseat_handicap", "player": 2, "status": "warriors",
                         "added": 1, "pending": 0})
        self.assertEqual(lines[0], "Civ VI's AI (row 3): AI bonuses raised from level 4 (Deity) to "
                                   "level 5 (8 effects over the game's own), "
                                   + hotseat.cheat_summary(5))
        self.assertEqual(lines[1], "Civ VI's AI (row 3): 1 extra Warrior placed")
        # Row 4 never spoke: said at the end of the first whole round.
        for player, turn in ((0, 1), (1, 1), (0, 2)):
            monitor.note_turn(player, turn)
        quiet = [line for line in lines if "said nothing" in line]
        self.assertEqual(len(quiet), 1, lines)
        self.assertTrue(quiet[0].startswith("⚠ row 4: AI bonuses were asked for"), quiet[0])

    def test_a_refusal_or_a_kept_level_is_a_warning(self):
        lines = []
        monitor = self.monitor([4, 4], lines)
        monitor.on_base({"kind": "hotseat_handicap", "player": 1, "status": "refused", "level": 4,
                         "why": "the AI bonuses currently need an Ancient Era start"})
        monitor.on_base({"kind": "hotseat_handicap", "player": 2, "status": "kept",
                         "saved": 1, "requested": 4})
        monitor.on_base({"kind": "hotseat_handicap", "player": 1, "status": "carried", "level": 4})
        self.assertEqual(lines, [
            "⚠ CIVVIS LeapOfFaith (seat 1): AI bonuses NOT on: the AI bonuses currently need an "
            "Ancient Era start",
            "⚠ CIVVIS JackOfAllTrades (seat 2): the save already gives it AI bonuses at level 1; "
            "level 4 is not given (levels are fixed when a game starts)",
            "CIVVIS LeapOfFaith (seat 1): AI bonuses at " + hotseat.cheat_summary(4)
            + ", carried by the save"])

    def test_silence_by_the_end_of_the_first_round_is_said(self):
        lines = []
        monitor = self.monitor([0, 4], lines)
        monitor.on_base({"kind": "hotseat_handicap", "player": 1, "status": "warriors",
                         "added": 0, "pending": 0})
        self.first_round(monitor)
        quiet = [line for line in lines if "said nothing" in line]
        self.assertEqual(len(quiet), 1, lines)
        self.assertTrue(quiet[0].startswith("⚠ row 3: AI bonuses were asked for"), quiet[0])
        self.assertIn("end of turn 1", quiet[0])
        # A table without bonuses, and a whole-table refusal already said, stay quiet.
        for levels, events in (([0], []), ([4], [{"player": -1, "status": "refused",
                                                  "why": "no gameplay turn hook"}])):
            lines = []
            monitor = self.monitor(levels, lines)
            for event in events:
                monitor.on_base({"kind": "hotseat_handicap", **event})
            self.first_round(monitor)
            self.assertFalse([line for line in lines if "said nothing" in line], lines)
        self.assertEqual(lines[0], "⚠ every CIVVIS seat: AI bonuses NOT on: no gameplay turn hook")

    def test_a_quick_games_silent_rows_are_said_and_a_load_is_no_seats_answer(self):
        """Live 2026-12-08 (hotseat-20261208T111728Z): the quick game's rows
        ("row" bonuses, named by no flag) said nothing for eight turns, and
        neither did the harness. Their seats are watched like a flag's; the
        script's own "loaded" word (seat -1) is said and answers for no seat."""
        lines = []
        monitor = self.monitor([0], lines)
        monitor.row_bonus_seats = [1, 2]
        monitor.on_base({"kind": "hotseat_handicap", "player": -1, "status": "loaded"})
        self.assertEqual(lines, ["the AI bonus script is running in the game "
                                 "(CivvisHotseatHandicap.lua)"])
        monitor.on_base({"kind": "hotseat_handicap", "player": 1, "status": "none",
                         "difficulty": "DIFFICULTY_PRINCE"})
        self.first_round(monitor)
        quiet = [line for line in lines if "said nothing" in line]
        self.assertEqual(len(quiet), 1, lines)
        self.assertTrue(quiet[0].startswith("⚠ row 3: AI bonuses were asked for"), quiet[0])
        self.assertIn("the quick game's rows", quiet[0])


if __name__ == "__main__":
    unittest.main()
