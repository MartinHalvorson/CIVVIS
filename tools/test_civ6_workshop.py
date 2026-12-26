#!/usr/bin/env python3
"""The Workshop build of the CIVVIS mod (tools/civ6_control/workshop.py)."""

from __future__ import annotations

import re
import sqlite3
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import install, workshop  # noqa: E402

try:  # Lua 5.1 in Python, where installed; CI's Lua runs the loader's own test.
    import lupa.lua51 as lua51
except ImportError:  # pragma: no cover
    lua51 = None

#: The settings the loader's Lua test reads back (mod/workshop_loader_test.lua,
#: `ROWS`): seat -1 is the base set, seat 3 one agent's.
FIXTURE = {
    -1: {"Hotseat": True, "HotseatNames": {"1": "CIVVIS Holy"}, "HotseatSeats": [1, 3],
         "OrdersDb": "/runs/x/orders.sqlite", "RunTag": "hotseat-x", "VictoriesOff": [],
         "Leader": None},
    3: {"HotseatSeat": 3, "HarnessFreshSeconds": 20, "RunTag": "hotseat-x-p3", "Speed": 1.5,
        "Hotseat": False},
}
LUA_ROWS = [
    (-1, "Hotseat", 0, "", "", "b", "true"),
    (-1, "HotseatNames", 0, "", "", "t", ""),
    (-1, "HotseatNames", 1, "1", "s", "s", "CIVVIS Holy"),
    (-1, "HotseatSeats", 0, "", "", "t", ""),
    (-1, "HotseatSeats", 1, "1", "i", "n", "1"),
    (-1, "HotseatSeats", 2, "2", "i", "n", "3"),
    (-1, "OrdersDb", 0, "", "", "s", "/runs/x/orders.sqlite"),
    (-1, "RunTag", 0, "", "", "s", "hotseat-x"),
    (-1, "VictoriesOff", 0, "", "", "t", ""),
    (3, "HarnessFreshSeconds", 0, "", "", "n", "20"),
    (3, "Hotseat", 0, "", "", "b", "false"),
    (3, "HotseatSeat", 0, "", "", "n", "3"),
    (3, "RunTag", 0, "", "", "s", "hotseat-x-p3"),
    (3, "Speed", 0, "", "", "n", "1.5"),
]


def person_config(**extra) -> dict:
    """A person-facing run's settings, the shape `manual_lobby_config` writes."""
    config = {
        "Hotseat": True, "RequireHarness": True, "HarnessRun": "hotseat-t",
        "HarnessFreshSeconds": 20, "RunTag": "hotseat-t", "OrdersDb": "/runs/t/orders.sqlite",
        "HotseatSeats": [1, 2, 3, 4, 5], "HotseatHumanSeats": [0], "HotseatCover": True,
        "HotseatAutoStart": True, "HotseatCoverSound": "music", "Speed": 1.25,
        "HotseatNames": {str(s): f"CIVVIS jack {s}" for s in range(1, 6)},
        "HotseatSeatLanes": {"2": "religious"}, "HotseatSeatAgents": {"2": "holy"},
        "GameModes": {"GAMEMODE_HEROES": False}, "VictoriesOff": [], "MaxTurns": None,
    }
    config.update(extra)
    return config


class RowsTest(unittest.TestCase):
    def test_the_rows_are_the_ones_the_lua_test_reads(self) -> None:
        rows = [row for seat in sorted(FIXTURE) for row in workshop.rows_for(FIXTURE[seat], seat)]
        self.assertEqual(sorted(rows), sorted(LUA_ROWS))

    def test_a_table_in_a_table_is_refused(self) -> None:
        with self.assertRaises(TypeError):
            workshop.rows_for({"Deep": {"a": [1]}}, -1)

    def test_each_seat_gets_what_its_baked_script_would(self) -> None:
        config = person_config()
        sets = workshop.seat_configs(config)
        self.assertEqual(sorted(sets), [-1, 1, 2, 3, 4, 5], "no rows for the person's seat")
        self.assertIn(0, workshop.seat_configs(person_config(HotseatStubSeats=[0])))
        self.assertIs(workshop.seat_configs(person_config(HotseatStubSeats=[0]))[0]["CivvisDecides"],
                      False)
        self.assertEqual(sets[-1], config)
        self.assertEqual(sets[2], install.hotseat_seat_config(config, 2))
        self.assertEqual(sets[2]["RunTag"], "hotseat-t-p2")
        self.assertEqual(sets[2]["VictoryLane"], "religious")

    def test_what_the_build_cannot_play(self) -> None:
        self.assertEqual(workshop.unsupported(person_config()), [])
        self.assertTrue(workshop.unsupported(person_config(RequireHarness=False)))
        self.assertEqual(workshop.unsupported(person_config(HotseatStubSeats=[0])), [],
                         "a check game's stand-in on seat 0")
        self.assertTrue(workshop.unsupported(person_config(HotseatSeats=[1, 2, 6])))
        self.assertTrue(workshop.unsupported(person_config(HotseatSeeThrough=True)))

    def test_the_seats_are_the_person_facing_installs(self) -> None:
        source = (Path(__file__).resolve().parent / "civ6_hotseat.py").read_text(encoding="utf-8")
        found = re.search(r"^MANUAL_SEATS = \[([\d, ]+)\]$", source, re.M)
        self.assertIsNotNone(found)
        self.assertEqual(tuple(int(s) for s in found.group(1).split(",")), workshop.SEATS)


class PublishTest(unittest.TestCase):
    def test_publish_replaces_the_last_run_and_withdraw_empties_it(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            db = Path(tmp) / "CIVVIS" / "civvis-config.sqlite"
            workshop.publish(person_config(RunTag="old"), db)
            workshop.publish(person_config(), db)
            with closing(sqlite3.connect(db)) as con:
                seats = [r[0] for r in con.execute("SELECT DISTINCT seat FROM config ORDER BY seat")]
                tags = dict(con.execute("SELECT seat, value FROM config WHERE key = 'RunTag'"))
                run = con.execute("SELECT value FROM meta WHERE key = 'run'").fetchone()[0]
            self.assertEqual(seats, [-1, 1, 2, 3, 4, 5])
            self.assertEqual(tags[-1], "hotseat-t")
            self.assertEqual(tags[4], "hotseat-t-p4")
            self.assertEqual(run, "hotseat-t")
            self.assertTrue(workshop.withdraw(db))
            with closing(sqlite3.connect(db)) as con:
                self.assertEqual(con.execute("SELECT COUNT(*) FROM config").fetchone()[0], 0)

    def test_a_run_it_cannot_play_is_refused_before_anything_is_written(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            db = Path(tmp) / "c.sqlite"
            with self.assertRaises(SystemExit):
                workshop.publish(person_config(RequireHarness=False), db)
            self.assertFalse(db.exists())


class BuildTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.tmp = tempfile.TemporaryDirectory()
        cls.out = workshop.build(Path(cls.tmp.name) / "CivvisWorkshop")
        cls.modinfo = (cls.out / "CivvisControl.modinfo").read_text(encoding="utf-8")

    @classmethod
    def tearDownClass(cls) -> None:
        cls.tmp.cleanup()

    def test_its_own_id_and_a_players_description(self) -> None:
        root = ET.fromstring(self.modinfo)
        self.assertEqual(root.get("id"), workshop.MOD_ID)
        self.assertNotIn("4d2c8b16-7e05-49af-a3c1-6b90d5f2e841", self.modinfo)
        self.assertEqual(root.findtext("Properties/Name"), "CIVVIS")
        self.assertIn("CIVVIS app", root.findtext("Properties/Description"))

    def test_every_listed_file_is_there_and_nothing_extra(self) -> None:
        root = ET.fromstring(self.modinfo)
        listed = {f.text for f in root.find("Files")}
        named = {f.text for f in root.iter("File")}
        self.assertLessEqual(named, listed, "every file an action names is listed")
        on_disk = {p.name for p in self.out.iterdir()}
        self.assertLessEqual(listed, on_disk)
        self.assertFalse([n for n in on_disk if n.endswith("_test.lua")])
        # The `--watch` overlay is a harness game's only (workshop.build's skip).
        for gone in ("CivvisQuickDeals.lua", "CivvisHotseatObserver.lua", "CivvisHotseatView.lua",
                     "config.json",
                     "CivvisControlAgent.lua", "CivvisControlAgent.xml",
                     "CivvisWatch.lua", "CivvisWatch.xml",
                     # ...and so is the person's own board (`--person-board`).
                     "CivvisPersonBoard.lua", "CivvisPersonBoard.xml"):
            self.assertNotIn(gone, on_disk)
        self.assertNotIn("CivvisWatch", self.modinfo)
        self.assertNotIn("CivvisPersonBoard", self.modinfo)

    def test_the_person_facing_shape(self) -> None:
        self.assertNotIn("<FrontEndActions>", self.modinfo)
        body = install.agent_body().encode("utf-8")
        for seat in workshop.CONTEXT_SEATS:
            self.assertIn(f"<File>CivvisControlAgentSeat{seat}.xml</File>", self.modinfo)
            self.assertTrue((self.out / f"CivvisControlAgentSeat{seat}.lua").read_bytes().endswith(body))
        self.assertEqual(workshop.CONTEXT_SEATS, (0, 1, 2, 3, 4, 5))
        self.assertIn('<AddUserInterfaces id="CivvisHotseatCoverUI">', self.modinfo)
        self.assertNotIn("<File>CivvisControlAgent.xml</File>", self.modinfo)
        self.assertNotIn("<File>CivvisControlAgent.lua</File>", self.modinfo)

    def test_no_run_is_baked_in(self) -> None:
        for script in self.out.glob("*.lua"):
            text = script.read_text(encoding="utf-8")
            self.assertNotIn("CivvisControlConfig = {\n", text, script.name)
            if script.name in install.SCRIPTS or script.name.startswith(("CivvisControlAgentSeat",
                                                                         "CivvisHotseatCover")):
                self.assertTrue(text.startswith("CivvisStatic = { seat = "), script.name)
                self.assertIn("CivvisControlConfig = CivvisStatic.load();", text)
            self.assertLessEqual(len(text.encode("utf-8")), install.LUA_SIZE_KNOWN_GOOD)
        seat3 = (self.out / "CivvisControlAgentSeat3.lua").read_text(encoding="utf-8")
        self.assertTrue(seat3.startswith("CivvisStatic = { seat = 3, paths = { "))
        heartbeat = (self.out / "CivvisControlHeartbeat.lua").read_text(encoding="utf-8")
        self.assertTrue(heartbeat.startswith("CivvisStatic = { seat = nil, "))

    def test_the_steamcmd_item(self) -> None:
        text = workshop.vdf(self.out, "12345", note="first")
        self.assertIn('"appid"\t\t"289070"', text)
        self.assertIn('"publishedfileid"\t"12345"', text)
        self.assertIn('"visibility"\t"2"', text)
        folder = str(self.out.resolve()).replace("\\", "\\\\").replace('"', '\\"')
        self.assertIn(f'"contentfolder"\t"{folder}"', text)


@unittest.skipIf(lua51 is None, "lupa is not installed (pip install lupa)")
class RoundTripTest(unittest.TestCase):
    """A real settings file read by the real loader, against the table the DLC
    install would have baked in (`install.prelude`)."""

    def lua_config(self, script: str, occupied: Path | None = None) -> dict:
        rt = lua51.LuaRuntime(unpack_returned_tuples=True)
        con = sqlite3.connect(":memory:")
        con.row_factory = sqlite3.Row

        def query(sql):
            rows = [dict(r) for r in con.execute(sql).fetchall()]
            return rt.table_from([rt.table_from(r) for r in rows])
        rt.globals().DB = rt.table_from({"Query": query})
        try:
            if occupied:
                con.execute("ATTACH DATABASE ? AS civvisboot", (str(occupied),))
            rt.execute(script)
            attached = [row["name"] for row in con.execute("PRAGMA database_list")]
            self.assertEqual("civvisboot" in attached, bool(occupied))
            return self.plain(rt.globals().CivvisControlConfig)
        finally:
            con.close()

    def plain(self, table) -> dict:
        out = {}
        for key, value in table.items():
            out[key] = self.plain(value) if lua51.lua_type(value) == "table" else value
        return out

    def test_every_script_reads_what_was_baked(self) -> None:
        config = person_config()
        with tempfile.TemporaryDirectory() as tmp:
            db = workshop.publish(config, Path(tmp) / "c.sqlite")
            for seat, baked in workshop.seat_configs(config).items():
                want = self.lua_config(install.prelude(baked) + "return")
                # Tell the loader its real test path. Rewriting only the SQL
                # would attach a different file than the one it must verify.
                got = self.lua_config(workshop.loader(None if seat < 0 else seat, {"test": db.resolve().as_posix()}))
                want["RequireHarness"] = True
                if seat > 0:
                    self.assertEqual(got["HotseatSeat"], seat)
                self.assertEqual(got, want, seat)

    def test_every_built_script_compiles(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out = workshop.build(Path(tmp) / "w")
            rt = lua51.LuaRuntime()
            compile_ = rt.eval("function(text, name) local f, err = loadstring(text, name) "
                               "return f ~= nil, err end")
            for script in sorted(out.glob("*.lua")):
                ok, err = compile_(script.read_text(encoding="utf-8"), script.name)
                self.assertTrue(ok, f"{script.name}: {err}")

    def test_no_settings_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp).resolve() / "missing" / "c.sqlite"
            got = self.lua_config(workshop.loader(2, {"test": path.as_posix()}))
        self.assertEqual(got, {"RequireHarness": True, "HotseatSeat": 2})

    def test_solo_ping_never_borrows_or_detaches_another_contexts_connection(self) -> None:
        # The host can return an empty table on a failed ATTACH. A row from a
        # different file must not come to life even if its run string matches.
        rt = lua51.LuaRuntime()
        with tempfile.TemporaryDirectory() as tmp, closing(sqlite3.connect(":memory:")) as con:
            old = Path(tmp).resolve() / "old.sqlite"
            new = old.with_name("new.sqlite")
            con.execute("ATTACH DATABASE ? AS civvisping", (old.as_posix(),))
            con.execute("CREATE TABLE civvisping.harness(run TEXT, beat INTEGER)")
            con.execute("INSERT INTO civvisping.harness VALUES ('solo', strftime('%s', 'now'))")
            con.commit()
            con.row_factory = sqlite3.Row

            def query(sql):
                try:
                    rows = con.execute(sql).fetchall()
                except sqlite3.Error:
                    rows = []
                return rt.table_from([rt.table_from(dict(row)) for row in rows])

            rt.globals().DB = rt.table_from({"Query": query})
            rt.execute(workshop.loader(None, {}))
            rt.globals().CivvisControlConfig = rt.table_from({
                "RequireHarness": True, "HarnessRun": "solo", "OrdersDb": new.as_posix()})
            script = (install.MOD_SOURCE / "CivvisSoloLive.lua").read_text(encoding="utf-8")
            rt.execute(script)
            self.assertFalse(rt.globals().CivvisSoloLive())
            self.assertEqual(con.execute("SELECT run FROM civvisping.harness").fetchone()[0], "solo")
            self.assertFalse(new.exists())
            con.execute("DETACH DATABASE civvisping")
            rt.globals().CivvisControlConfig.OrdersDb = old.as_posix()
            rt.execute(script)
            self.assertTrue(rt.globals().CivvisSoloLive())
            self.assertNotIn("civvisping", [row["name"] for row in con.execute("PRAGMA database_list")])

    def test_a_name_in_use_is_never_borrowed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            present = workshop.publish(person_config(), Path(tmp) / "occupied.sqlite").resolve()
            for path in (present, present.with_name("other.sqlite")):
                got = self.lua_config(workshop.loader(None, {"test": path.as_posix()}), occupied=present)
                self.assertEqual(got, {"RequireHarness": True})


if __name__ == "__main__":
    unittest.main()
