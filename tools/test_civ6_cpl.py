"""Test the competitive mod cache without needing the game or a network connection."""

from __future__ import annotations

import io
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


if __name__ == "__main__":
    unittest.main()
