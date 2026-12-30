"""Test the competitive mod cache without needing the game or a network connection."""

from __future__ import annotations

import io
import sqlite3
import sys
import tarfile
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl  # noqa: E402


def archive(files, link=None):
    data = io.BytesIO()
    with tarfile.open(fileobj=data, mode="w:gz") as writer:
        for name, contents in files.items():
            entry = tarfile.TarInfo(name)
            entry.size = len(contents)
            writer.addfile(entry, io.BytesIO(contents))
        if link:
            entry = tarfile.TarInfo("repo-abc/link")
            entry.type = tarfile.SYMTYPE
            entry.linkname = link
            writer.addfile(entry)
    data.seek(0)
    return data


class Releases(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "source"
        self.source.mkdir()
        self.mod = self.source / "sample.modinfo"
        self.mod.write_text('<Mod id="id"><Properties><EnabledByDefault>0</EnabledByDefault></Properties></Mod>')
        self.sample = cpl.Release("repo", "1.0", 2, "abc", "id", cpl.content_digest(self.source))
        self.cache = self.root / "cache"

    def test_fetch_is_atomic_pinned_and_reusable_offline(self):
        key = "repo-abc/sample.modinfo"
        with self.assertRaisesRegex(ValueError, "differs"):
            self.sample.fetch(self.cache, opener=Mock(return_value=archive({key: b"bad"})))
        self.assertEqual(list(self.cache.iterdir()), [])
        get = Mock(return_value=archive({key: self.mod.read_bytes()}))
        name = self.sample.fetch(self.cache, opener=get)
        self.assertEqual(name, self.sample.fetch(self.cache, opener=get))
        get.assert_called_once_with(self.sample.url, timeout=180)
        (name / "extra").write_text("foreign file")
        with self.assertRaisesRegex(ValueError, "differs"):
            self.sample.fetch(self.cache, opener=get)
        self.assertTrue((name / "extra").exists())
        with self.assertRaisesRegex(ValueError, "manifest"):
            replace(self.sample, mod_id="other").verify(self.source)

    def test_refuse_unexpected_paths_and_links(self):
        for i, bad in enumerate(["repo-abc/../escape", "repo-abc/..\\escape", "/escape", "wrong/x", "repo-abc/C:/x"]):
            with self.subTest(bad), self.assertRaises(ValueError):
                cpl.unpack(archive({bad: b"wrong"}), self.root / str(i), "repo-abc")
        with self.assertRaises(ValueError):
            cpl.unpack(archive({}, link="../escape"), self.root / "links", "repo-abc")
        self.assertFalse((self.root / "escape").exists())

    def test_stage_checks_copies_and_never_edits_the_source_or_overwrites_a_mod(self):
        mods = self.root / "mods"
        mods.mkdir()
        with patch.object(cpl, "RELEASES", (replace(self.sample, repository="source"),)), \
                patch.object(cpl, "preset", return_value={}):
            receipt = cpl.stage(self.root, mods)
            self.assertEqual(receipt["mods"]["source"]["digest"], self.sample.digest)
            self.assertIn("<EnabledByDefault>1<", (mods / "source" / self.mod.name).read_text())
            self.assertIn("<EnabledByDefault>0<", self.mod.read_text())
            with self.assertRaises(FileExistsError):
                cpl.stage(self.root, mods)

    def test_parse_distinct_mph_presets_and_the_separate_wonder_filter(self):
        self.mod.write_text('<Mod><FrontEndActions><UpdateDatabase id="CPL_SETTINGS">'
                            '<File>first.sql</File><File>values.xml</File></UpdateDatabase></FrontEndActions></Mod>')
        rows = "".join(f'<Row SourceId="MPH_PRESET" SourceValue="{i}" TargetGroup="{g}" '
                       f'TargetId="{k}" TargetValue="{v}"/>' for i, g, k, v in (
                           (2, "Map", "resources", 3), (4, "Map", "resources", 2),
                           (2, "Game", "NO_TRADING_GOLD", 1), (4, "Game", "NO_TRADING_GOLD", 0)))
        settings = self.source / "values.xml"
        settings.write_text(f"<GameInfo><ConfigurationUpdates>{rows}</ConfigurationUpdates></GameInfo>")
        ui = self.source / "ui"
        ui.mkdir()
        host = ui / "hostgame.lua"
        host.write_text('function Premier_League_Natural_Wonders()\nlocal t = {"FEATURE_BERMUDA_TRIANGLE", '
                        '"FEATURE_MATTERHORN", "FEATURE_NAMIB"}\nend\n')
        ffa = cpl.preset(self.source, "ffa")
        premier = cpl.preset(self.source, "premier")
        self.assertEqual(ffa, {"Map": {"resources": "3"}, "Game": {"NO_TRADING_GOLD": "1"}})
        self.assertEqual(premier["Game"]["NO_TRADING_GOLD"], "0")
        self.assertEqual(premier["Map"]["resources"], "2")
        self.assertEqual(len(premier["Game"]["EXCLUDE_NATURAL_WONDERS"]), 3)
        host.write_text(host.read_text().replace("FEATURE_NAMIB", "FEATURE_WRONG"))
        with self.assertRaisesRegex(ValueError, "wonder"):
            cpl.preset(self.source, "premier")
        settings.write_text("<GameInfo/>")
        with self.assertRaisesRegex(ValueError, "updates"):
            cpl.preset(self.source, "ffa")

    def test_non_broadcast_release_set(self):
        self.assertEqual({r.item: r.version for r in cpl.RELEASES},
                         {2865001760: "7.5.1", 3533091092: "2.1", 3179425402: "1.40.1", 3307282026: "1.8.0"})
        self.assertEqual(len({r.mod_id for r in cpl.RELEASES}), 4)
        self.assertEqual(cpl.PRESETS, {"ffa": 2, "premier": 4})
        for r in cpl.RELEASES:
            self.assertRegex(r.digest, r"^[0-9a-f]{64}$")
            self.assertRegex(r.commit, r"^[0-9a-f]{40}$")



class HotSeatTable(unittest.TestCase):
    """The league's mods beside CIVVIS Control, for `civ6_hotseat.py --league`."""

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        source = self.root / "cache" / "BetterBalancedGame"
        source.mkdir(parents=True)
        self.mod = source / "sample.modinfo"
        self.mod.write_text('<Mod id="id"><Properties><Name>x</Name></Properties></Mod>')
        release = cpl.Release("BetterBalancedGame", "1.0", 2, "abc", "id", cpl.content_digest(source))
        for name, value in (("RELEASES", (release,)), ("cache", lambda: self.root / "cache")):
            patcher = patch.object(cpl, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)
        self.dlc = self.root / "DLC"
        (self.dlc / "Expansion2").mkdir(parents=True)

    def test_a_table_puts_the_mods_in_switched_on_and_takes_only_them_out(self):
        self.assertTrue(cpl.sync(self.dlc, True))
        copy = self.dlc / (cpl.INSTALLED_PREFIX + "BetterBalancedGame") / self.mod.name
        self.assertIn("<EnabledByDefault>1<", copy.read_text())
        self.assertNotIn("EnabledByDefault", self.mod.read_text())
        self.assertFalse(cpl.sync(self.dlc, True), "a right copy is left alone")
        copy.write_text("changed")
        self.assertTrue(cpl.sync(self.dlc, True), "a changed copy is written again")
        self.assertTrue(cpl.sync(self.dlc, False))
        self.assertFalse(cpl.sync(self.dlc, False))
        self.assertEqual([p.name for p in self.dlc.iterdir()], ["Expansion2"])

    def test_the_installers_own_writer_puts_the_mods_in_and_takes_them_out(self):
        put, gone = [], []
        cpl.sync(self.dlc, True, replace_dir=lambda source, target: put.append(target.name))
        self.assertEqual(put, [cpl.INSTALLED_PREFIX + "BetterBalancedGame"])
        cpl.sync(self.dlc, True)
        cpl.sync(self.dlc, False, remove_dir=lambda folder: gone.append(folder.name))
        self.assertEqual(gone, put)

    def test_a_host_without_the_mods_is_told_how_to_get_them(self):
        self.assertIsNone(cpl.problem())
        self.mod.unlink()
        self.assertIn("tools.civ6_control.cpl fetch", cpl.problem())

    def test_a_victory_switched_off_stays_off_after_bbgs_own_rows(self):
        db = sqlite3.connect(":memory:")
        db.executescript("""
            CREATE TABLE Victories (VictoryType, EnabledByDefault);
            CREATE TABLE Parameters (ParameterId, DefaultValue);
            CREATE TABLE ConfigurationUpdates (SourceId, SourceValue, TargetId, TargetValue);
            INSERT INTO Victories VALUES ('VICTORY_DIPLOMATIC', 1), ('VICTORY_CULTURE', 1);
            INSERT INTO Parameters VALUES ('VICTORY_DIPLOMATIC', 1), ('VICTORY_CULTURE', 1);
            INSERT INTO ConfigurationUpdates VALUES
                ('VictoryDiploSetting', 2, 'VICTORY_DIPLOMATIC', 1),
                ('VictoryCulturalSetting', 2, 'VICTORY_CULTURE', 1);""")
        db.executescript(cpl.victories_off_sql(["VICTORY_DIPLOMATIC"]))
        for table, name, value in (("Victories", "VictoryType", "EnabledByDefault"),
                                   ("Parameters", "ParameterId", "DefaultValue"),
                                   ("ConfigurationUpdates", "TargetId", "TargetValue")):
            self.assertEqual(dict(db.execute(f"SELECT {name}, {value} FROM {table}")),
                             {"VICTORY_DIPLOMATIC": 0, "VICTORY_CULTURE": 1})

    def test_the_lobby_is_the_presets_but_the_table_keeps_its_own_size(self):
        values = {"Game": {"GAME_NO_BARBARIANS": "1", "NO_DUPLICATE_CIVILIZATIONS": "0", "GAME_START_ERA": "ERA_ANCIENT", "BAN": ["a"]},
                  "Map": {"MAP_SIZE": "MAPSIZE_LARGE", "resources": "3"}}
        with patch.object(cpl, "preset", return_value=values):
            rows = cpl.lobby_rows("ffa", "RULESET_X")
        self.assertIn('TargetId="GAME_NO_BARBARIANS" TargetValue="1" Static="1"', rows)
        self.assertIn('TargetId="GAME_START_ERA" TargetValue="ERA_ANCIENT" Hash="1"', rows)
        self.assertIn('TargetGroup="Map" TargetId="resources" TargetValue="3"', rows)
        # The series' own values stand over the preset's.
        self.assertIn('TargetId="NO_DUPLICATE_CIVILIZATIONS" TargetValue="1"', rows)
        self.assertIn('TargetId="GAME_REALISM" TargetValue="1"', rows)
        self.assertIn('TargetGroup="Map" TargetId="start" TargetValue="1"', rows)
        self.assertEqual(rows.count('SourceValue="RULESET_X"'), 6)
        self.assertNotIn("MAP_SIZE", rows)
        self.assertNotIn("BAN", rows)


if __name__ == "__main__":
    unittest.main()
