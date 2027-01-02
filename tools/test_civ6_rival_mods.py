#!/usr/bin/env python3
"""Rival AI mods (`civ6_control/rival_mods.py`): fetch, install, read back.

Operator 2026-12-06: "we should test our top strategies against the existing
mods too. real strategy or whatever else is best." A game filed under a rival
AI mod must have been played against it, and a stock-AI game must not have
been: each half is asserted here, from the registry down to the in-game answer
`civ6_play` checks.
"""

from __future__ import annotations

import contextlib
import io
import json
import sqlite3
import sys
import tarfile
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_civvis_climb as climb  # noqa: E402
import civ6_play  # noqa: E402
from civ6_control import install, rival_mods, rivals  # noqa: E402

MODINFO = (
    "﻿<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
    "<Mod id=\"11111111-2222-3333-4444-555555555555\" version=\"1\">\n"
    "\t<Properties>\n\t\t<Name>Fake AI</Name>\n\t</Properties>\n"
    "\t<InGameActions>\n\t\t<UpdateDatabase id=\"x\">\n"
    "\t\t\t<Properties><LoadOrder>200</LoadOrder></Properties>\n"
    "\t\t\t<File>ai.sql</File>\n\t\t</UpdateDatabase>\n\t</InGameActions>\n</Mod>\n")
FILES = {"FakeAI.modinfo": MODINFO, "ai.sql": "UPDATE AiFavoredItems SET Value = 1;\n",
         "Lua/think.lua": "-- thinking\n"}


def fake_mod(digest: str) -> rival_mods.RivalMod:
    return rival_mods.RivalMod(
        name="fake-ai", title="Fake AI", mod_id="11111111-2222-3333-4444-555555555555",
        modinfo="FakeAI.modinfo", repository="someone/fake-ai", release="v1",
        commit="0" * 40, digest=digest)


def write_files(root: Path, files=FILES) -> Path:
    for rel, text in files.items():
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    return root


def archive(files=FILES, top="fake-ai-0000", extra=()) -> bytes:
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w:gz") as tar:
        for rel, text in list(files.items()) + list(extra):
            data = text.encode("utf-8")
            info = tarfile.TarInfo(f"{top}/{rel}" if top else rel)
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    return buffer.getvalue()


class Opener:
    def __init__(self, data: bytes):
        self.data, self.urls = data, []

    def __call__(self, url, timeout=None):
        self.urls.append(url)
        return io.BytesIO(self.data)


class RegistryTest(unittest.TestCase):
    def test_every_mod_is_named_with_the_version_its_pin_holds(self) -> None:
        # Operator 2026-12-08: "lets make sure to label rhai and any other mods
        # with the correct version we are testing". RHAI's pinned update
        # (1710250960) is its author's v3.2.8 in the Workshop change notes;
        # Real Strategy's commit is its v2.3.1; the others number no release.
        labels = {name: mod.label for name, mod in rival_mods.REGISTRY.items()}
        self.assertEqual((labels["rhai"], labels["rhai-5"], labels["real-strategy"], labels["ai-plus"]),
                         ("RHAI v3.2.8", "RHAI v5.222 Beta", "Real Strategy v2.3.1", "AI+ (2019-03-15)"))
        self.assertEqual(len(set(labels.values())), len(labels), "two mods share a name")
        for mod in rival_mods.REGISTRY.values():
            with self.subTest(mod.name):
                version = mod.release.split(" (")[0] if mod.release.startswith("v") else \
                    "(" + mod.release.removeprefix("Workshop ") + ")"
                if mod.base:            # the same release, and what we took out
                    self.assertEqual(mod.label, labels[mod.base].removesuffix(" Beta") + " Fair")
                    version = version.removesuffix(" Beta") + " Fair"
                self.assertTrue(mod.label.endswith(version), (mod.label, mod.release))

    def test_the_pages_name_each_mod_as_the_registry_does(self) -> None:
        # The ELO Rankings and the Tournaments page read `elo_page.MODS`.
        sys.path.insert(0, str(HERE.parent / "beta"))
        import elo_page  # noqa: E402
        self.assertEqual(elo_page.MODS, {name: rival_mods.REGISTRY[name].label for name in elo_page.MODS})
        self.assertTrue({"rhai", "rhai-5"} <= set(elo_page.MODS))
        self.assertTrue({"rhai", "rhai-5"} <= set(elo_page.MODS_LISTED))
        # Operator 2026-12-24: "yes non cheating RHAI should be on the table".
        self.assertEqual(list(elo_page.MODS_AT_PRINCE), [mod.name for mod in rival_mods.FAIR_MODS])

    def test_real_strategy_is_registered_at_its_last_release(self) -> None:
        mod = rival_mods.REGISTRY["real-strategy"]
        self.assertEqual((mod.mod_id, mod.release, mod.modinfo),
                         ("99D9DDFE-85FB-2D92-1893-92A015B5899A", "v2.3.1", "RealStrategy.modinfo"))
        self.assertRegex(mod.commit, r"^[0-9a-f]{40}$")
        self.assertRegex(mod.digest, r"^[0-9a-f]{64}$")
        self.assertEqual(mod.archive_url,
                         f"https://codeload.github.com/Infixo/Civ6-Real-Strategy/tar.gz/{mod.commit}")

    def test_names_are_checked_sorted_and_deduplicated(self) -> None:
        self.assertEqual(rival_mods.parse_names(None), [])
        self.assertEqual(rival_mods.parse_names(""), [])
        self.assertEqual(rival_mods.parse_names(" real-strategy, real-strategy ,"), ["real-strategy"])
        self.assertEqual(rival_mods.parse_names(["real-strategy"]), ["real-strategy"])
        with self.assertRaisesRegex(ValueError, "realstrategy"):
            rival_mods.parse_names("realstrategy")

    def test_our_own_mod_is_an_opponent_that_plays_alone(self) -> None:
        own = rival_mods.OWN_NAME
        self.assertEqual(rival_mods.parse_opponents(f" {own},{own}"), [own])
        self.assertEqual(rival_mods.parse_opponents([own]), [own])
        self.assertEqual(rival_mods.parse_opponents(None), [])
        self.assertEqual(rival_mods.parse_opponents("real-strategy"), ["real-strategy"])
        self.assertIsNone(rival_mods.problem(own), "there is nothing to fetch")
        with self.assertRaisesRegex(ValueError, "plays alone"):
            rival_mods.parse_opponents(f"real-strategy,{own}")
        with self.assertRaisesRegex(ValueError, "realstrategy"):
            rival_mods.parse_opponents(f"realstrategy,{own}")
        with self.assertRaisesRegex(ValueError, own):
            rival_mods.parse_names(own)  # the hot seat's list stays the fetched mods
        trial = rival_mods.TRIAL_NAME
        self.assertEqual(rival_mods.parse_opponents(trial), [trial])
        self.assertIsNone(rival_mods.problem(trial))
        for both in (f"{own},{trial}", f"{trial},real-strategy"):
            with self.assertRaisesRegex(ValueError, "plays alone"):
                rival_mods.parse_opponents(both)

    def test_reported_ids_map_back_to_names_whatever_their_case(self) -> None:
        rs = rival_mods.REGISTRY["real-strategy"].mod_id
        self.assertEqual(rival_mods.names_for_ids([rs.lower(), "not-a-rival"]), ["real-strategy"])
        self.assertEqual(rival_mods.names_for_ids(None), [])
        self.assertIn(rs, rival_mods.known_ids())

    def test_two_releases_of_one_mod_are_told_apart_by_what_was_asked_for(self) -> None:
        shared = rival_mods.REGISTRY["rhai-5"].mod_id
        self.assertEqual(shared, rival_mods.REGISTRY["rhai-5-227"].mod_id)
        self.assertEqual(rival_mods.names_for_ids([shared]), ["rhai-5"])
        self.assertEqual(rival_mods.names_for_ids([shared], ["rhai-5-227"]), ["rhai-5-227"])
        # Asked for, but not on: what was asked for is never the answer by itself.
        self.assertEqual(rival_mods.names_for_ids([], ["rhai-5-227"]), [])
        self.assertEqual(rival_mods.known_ids().count(shared), 1)


class ModinfoTest(unittest.TestCase):
    def test_only_the_mods_own_properties_get_the_flag(self) -> None:
        text = rival_mods.enabled_by_default(MODINFO)
        self.assertEqual(text.count("<EnabledByDefault>1</EnabledByDefault>"), 1)
        head, _, rest = text.partition("<EnabledByDefault>1</EnabledByDefault>")
        self.assertTrue(head.rstrip().endswith("<Properties>"))
        self.assertNotIn("<InGameActions>", head)
        self.assertIn("<Properties><LoadOrder>200</LoadOrder></Properties>", rest)

    def test_an_existing_flag_is_replaced_not_doubled(self) -> None:
        off = MODINFO.replace("<Name>", "<EnabledByDefault>0</EnabledByDefault><Name>")
        text = rival_mods.enabled_by_default(off)
        self.assertNotIn("<EnabledByDefault>0", text)
        self.assertEqual(text.count("<EnabledByDefault>1</EnabledByDefault>"), 1)

    def test_a_modinfo_without_properties_is_refused(self) -> None:
        with self.assertRaises(ValueError):
            rival_mods.enabled_by_default("<Mod id=\"x\"></Mod>")


class FetchAndSyncTest(unittest.TestCase):
    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        digest = rival_mods.content_digest(write_files(self.root / "reference"))
        self.mod = fake_mod(digest)
        for patcher in (patch.dict(rival_mods.REGISTRY, {"fake-ai": self.mod}),
                        patch.dict("os.environ", {rival_mods.HOME_ENV: str(self.root / "home")})):
            patcher.start()
            self.addCleanup(patcher.stop)

    def test_the_digest_follows_every_file_and_its_path(self) -> None:
        moved = write_files(self.root / "moved", {**FILES, "ai.sql": "UPDATE x;\n"})
        self.assertNotEqual(rival_mods.content_digest(moved), self.mod.digest)
        renamed = dict(FILES)
        renamed["Lua/other.lua"] = renamed.pop("Lua/think.lua")
        self.assertNotEqual(rival_mods.content_digest(write_files(self.root / "renamed", renamed)),
                            self.mod.digest)

    def test_fetch_unpacks_the_pinned_release_and_verifies_it(self) -> None:
        self.assertIn("not fetched", rival_mods.problem("fake-ai"))
        opener = Opener(archive())
        target = rival_mods.fetch("fake-ai", opener=opener)
        self.assertEqual(opener.urls, [self.mod.archive_url])
        self.assertEqual(target, self.root / "home" / "fake-ai")
        self.assertIsNone(rival_mods.problem("fake-ai"))

    def test_a_release_that_does_not_match_the_digest_is_not_kept(self) -> None:
        with self.assertRaisesRegex(ValueError, "digest"):
            rival_mods.fetch("fake-ai", opener=Opener(archive({**FILES, "ai.sql": "DROP TABLE x;\n"})))
        self.assertFalse((self.root / "home" / "fake-ai").exists())

    def test_an_archive_path_leaving_its_folder_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "unsafe"):
            rival_mods.fetch("fake-ai", opener=Opener(archive(extra=[("../escape.lua", "x")])))

    def test_a_changed_source_is_a_problem_not_a_silent_install(self) -> None:
        rival_mods.fetch("fake-ai", opener=Opener(archive()))
        (self.root / "home" / "fake-ai" / "ai.sql").write_text("changed\n")
        self.assertIn("does not hold", rival_mods.problem("fake-ai"))
        with self.assertRaises(SystemExit):
            rival_mods.sync(self.root / "DLC", ["fake-ai"])

    def test_sync_holds_exactly_the_named_mods(self) -> None:
        rival_mods.fetch("fake-ai", opener=Opener(archive()))
        dlc = self.root / "DLC"
        (dlc / "Expansion2").mkdir(parents=True)
        (dlc / "CivvisRival_Stale").mkdir()
        self.assertTrue(rival_mods.sync(dlc, ["fake-ai"]))
        copy = dlc / rival_mods.installed_folder("fake-ai")
        self.assertEqual(copy.name, "CivvisRival_FakeAi")
        self.assertIn("<EnabledByDefault>1</EnabledByDefault>", (copy / "FakeAI.modinfo").read_text())
        self.assertTrue((copy / "Lua" / "think.lua").is_file())
        self.assertFalse((dlc / "CivvisRival_Stale").exists(), "an unnamed copy goes")
        self.assertTrue((dlc / "Expansion2").is_dir(), "nothing without the prefix is touched")
        self.assertEqual(rival_mods.installed_names(dlc), ["fake-ai"])
        self.assertFalse(rival_mods.sync(dlc, ["fake-ai"]), "the same copy again is no change")
        self.assertTrue(rival_mods.sync(dlc, []))
        self.assertEqual(rival_mods.installed_names(dlc), [])
        self.assertTrue((dlc / "Expansion2").is_dir())
        self.assertFalse(rival_mods.sync(self.root / "absent", []))


class WorkshopTest(unittest.TestCase):
    """A Workshop mod comes through the local Steam client (`steam_workshop`), and
    is pinned like a GitHub release: by its content digest."""

    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.item = write_files(self.root / "steam" / "3019772473")
        self.mod = rival_mods.RivalMod(
            name="fake-workshop", title="Fake Workshop AI",
            mod_id="11111111-2222-3333-4444-555555555555", modinfo="FakeAI.modinfo",
            digest=rival_mods.content_digest(self.item), release="Workshop 2024-03-12",
            workshop_id=3019772473, workshop_updated=1710201600)
        for patcher in (patch.dict(rival_mods.REGISTRY, {"fake-workshop": self.mod}),
                        patch.dict("os.environ", {rival_mods.HOME_ENV: str(self.root / "home")})):
            patcher.start()
            self.addCleanup(patcher.stop)
        self.asked = []

    def downloader(self, item_id):
        self.asked.append(item_id)
        return {"folder": str(self.item), "time_updated": 1710201600}

    def test_a_workshop_mod_is_fetched_through_steam_and_verified(self) -> None:
        self.assertEqual(self.mod.source, "Steam Workshop item 3019772473")
        target = rival_mods.fetch("fake-workshop", downloader=self.downloader)
        self.assertEqual(self.asked, [3019772473])
        self.assertEqual(target, self.root / "home" / "fake-workshop")
        self.assertIsNone(rival_mods.problem("fake-workshop"))

    def test_an_updated_item_is_refused_until_it_is_pinned_again(self) -> None:
        (self.item / "ai.sql").write_text("UPDATE AiFavoredItems SET Value = 2;\n")
        with self.assertRaisesRegex(ValueError, "changed since it was pinned"):
            rival_mods.fetch("fake-workshop", downloader=self.downloader)
        self.assertFalse((self.root / "home" / "fake-workshop").exists())

    def test_a_legacy_single_file_item_is_unzipped(self) -> None:
        import zipfile
        legacy = self.root / "legacy.zip"
        with zipfile.ZipFile(legacy, "w") as archive_file:
            for rel, text in FILES.items():
                archive_file.writestr(rel, text)
        rival_mods.fetch("fake-workshop", downloader=lambda _id: {"folder": str(legacy)})
        self.assertIsNone(rival_mods.problem("fake-workshop"))

    def test_a_zip_path_leaving_its_folder_is_refused(self) -> None:
        import zipfile
        legacy = self.root / "evil.zip"
        with zipfile.ZipFile(legacy, "w") as archive_file:
            archive_file.writestr("../escape.lua", "x")
        with self.assertRaisesRegex(ValueError, "unsafe"):
            rival_mods.fetch("fake-workshop", downloader=lambda _id: {"folder": str(legacy)})

    def test_inspect_describes_what_a_pin_needs(self) -> None:
        info = rival_mods.inspect(3019772473, downloader=self.downloader,
                                  details=lambda ids: {3019772473: {
                                      "title": "RomanHoliday's AI Rework (RHAI)",
                                      "time_updated": 1710201600, "subscriptions": 55297}})
        self.assertEqual(info["digest"], self.mod.digest)
        self.assertEqual(info["title"], "RomanHoliday's AI Rework (RHAI)")
        [modinfo] = info["modinfos"]
        self.assertEqual(modinfo["modinfo"], "FakeAI.modinfo")
        self.assertEqual(modinfo["mod_id"], "11111111-2222-3333-4444-555555555555")
        self.assertEqual(modinfo["name"], "Fake AI")
        self.assertEqual(modinfo["actions"], {"UpdateDatabase": 1})

    def test_every_registered_mod_names_one_source(self) -> None:
        for mod in rival_mods.REGISTRY.values():
            self.assertEqual([bool(mod.workshop_id), bool(mod.repository), bool(mod.base)].count(True), 1, mod.name)
            self.assertIn(mod.kind, ("ai", "difficulty"), mod.name)
            self.assertRegex(mod.digest, r"^[0-9a-f]{64}$", mod.name)


class InstallTest(unittest.TestCase):
    """The installer puts the rivals beside CIVVIS Control, and only for the run
    that names them (the same fixture as test_civ6_control_install's)."""

    UNATTENDED = {"RunTag": "u", "Play": True}
    PERSON = {"RunTag": "p", "RequireHarness": True, "HarnessRun": "p", "HotseatSeats": [1]}

    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        self.mods = self.root / "Documents" / "Mods"
        self.dlc = self.root / "Assets" / "DLC"
        self.dlc.mkdir(parents=True)
        self.drops = Mock()
        digest = rival_mods.content_digest(write_files(self.root / "reference"))

        def write(target: Path, config: dict) -> None:
            target.mkdir(parents=True, exist_ok=True)
            (target / "CivvisControl.modinfo").write_text("<Mod/>")
            (target / "config.json").write_text(json.dumps(config))

        for patcher in (
                patch.dict(rival_mods.REGISTRY, {"fake-ai": fake_mod(digest)}),
                patch.dict("os.environ", {rival_mods.HOME_ENV: str(self.root / "home")}),
                patch.object(install.env, "scanned_user_mods_dir", side_effect=lambda: self.mods),
                patch.object(install.env, "windows_fallback_mods_dir", return_value=None),
                patch.object(install.env, "assets_dir", return_value=self.root / "Assets"),
                patch.object(install, "_write_mod", side_effect=write),
                patch.object(install, "_drop_mod_index", self.drops)):
            patcher.start()
            self.addCleanup(patcher.stop)
        rival_mods.fetch("fake-ai", opener=Opener(archive()))

    def test_a_run_naming_a_rival_gets_it_beside_the_control_mod(self) -> None:
        target = install.install({**self.UNATTENDED, "RivalMods": ["fake-ai"]})
        self.assertEqual(target, self.dlc / install.MOD_NAME)
        self.assertEqual(rival_mods.installed_names(self.dlc), ["fake-ai"])
        self.assertGreaterEqual(self.drops.call_count, 1, "the DLC tree's index must go")

    def test_a_cached_download_does_not_supply_an_opponent(self) -> None:
        steam = self.root / "steam"
        item = steam / str(rival_mods.OWN_WORKSHOP_ITEM)
        local = self.dlc / rival_mods.installed_folder(rival_mods.OWN_NAME)
        asked = {**self.UNATTENDED, "RivalMods": [rival_mods.OWN_NAME], "AiFixSeats": "1,3,5"}
        with patch("civ6_control.player_mods.workshop_content_dirs", return_value=[steam]), \
                patch("civ6_control.steam_workshop.subscribed") as subscribed:
            self.assertIsNone(rival_mods.own_subscribed())
            subscribed.assert_not_called()
            item.mkdir(parents=True)
            manifest = item / "CivvisRivals.modinfo"
            manifest.write_text("Steam's copy")
            for state in (False, True, False, None):
                subscribed.return_value = state
                install.install(asked)
                self.assertEqual(local.is_dir(), state is False)
                self.assertEqual(manifest.read_text(), "Steam's copy")

    def test_our_own_mod_is_built_unless_steam_keeps_it(self) -> None:
        folder = self.dlc / rival_mods.installed_folder(rival_mods.OWN_NAME)
        asked = {**self.UNATTENDED, "RivalMods": [rival_mods.OWN_NAME], "AiFixSeats": "1,2,3,4,5"}
        with patch.object(rival_mods, "own_subscribed", return_value=None):
            install.install(asked)
            self.assertTrue(folder.is_dir())
        with patch.object(rival_mods, "own_subscribed", return_value=self.root):
            install.install(asked)
            self.assertFalse(folder.exists(), "Steam's copy plays; a second is the same mod twice")
        with self.assertRaises(SystemExit):
            install.install({**self.PERSON, "RivalMods": [rival_mods.OWN_NAME]})

    def test_a_trial_build_is_installed_whatever_steam_keeps_and_leaves_with_the_game(self) -> None:
        folder = self.dlc / rival_mods.installed_folder(rival_mods.TRIAL_NAME)
        asked = {**self.UNATTENDED, "RivalMods": [rival_mods.TRIAL_NAME],
                 "AiFixSeats": "1,2,3,4,5", "AiFixTrial": True}
        with patch.object(rival_mods, "own_subscribed", return_value=self.root):
            install.install(asked)
            self.assertTrue(folder.is_dir())
            self.assertFalse((self.dlc / rival_mods.installed_folder(rival_mods.OWN_NAME)).exists())
            install.install(self.UNATTENDED)
            self.assertFalse(folder.exists(), "the next game is not played against it")

    def test_the_next_run_without_one_takes_it_away(self) -> None:
        install.install({**self.UNATTENDED, "RivalMods": ["fake-ai"]})
        install.install(self.UNATTENDED)
        self.assertEqual(rival_mods.installed_names(self.dlc), [])
        self.assertTrue((self.dlc / install.MOD_NAME).is_dir())

    def test_an_unchanged_restart_in_place_touches_nothing(self) -> None:
        config = {**self.UNATTENDED, "RivalMods": ["fake-ai"]}
        install.install(config)
        copy = self.dlc / rival_mods.installed_folder("fake-ai")
        stamp = (copy / "FakeAI.modinfo").stat().st_mtime_ns
        self.assertFalse(install.sync_rival_mods(self.dlc / install.MOD_NAME, ["fake-ai"]))
        self.assertEqual((copy / "FakeAI.modinfo").stat().st_mtime_ns, stamp)

    def test_a_persons_game_never_gets_one(self) -> None:
        with self.assertRaises(SystemExit):
            install.install({**self.PERSON, "RivalMods": ["fake-ai"]})
        install.install({**self.UNATTENDED, "RivalMods": ["fake-ai"]})
        drops = self.drops.call_count
        install.install(self.PERSON)
        self.assertEqual(rival_mods.installed_names(self.dlc), [],
                         "an unattended run's opponent must not stay for a person's game")
        self.assertGreater(self.drops.call_count, drops)

    def test_uninstall_takes_every_copy(self) -> None:
        install.install({**self.UNATTENDED, "RivalMods": ["fake-ai"]})
        self.assertTrue(install.uninstall())
        self.assertEqual(rival_mods.installed_names(self.dlc), [])


class SubscriptionBonusTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.item = self.root / "subscribed"
        self.target = self.root / "control"
        self.item.mkdir()
        self.config = {"RunTag": "u", "Play": True, "RivalMods": [rival_mods.OWN_NAME],
                       "AiFixSeats": "1,2,3", "AiFixLineup": "split",
                       "AiFixBonuses": {"1": -3, "3": -3}, "AiFixExactDifficulty": True}
        for patcher in (
                patch.object(install, "install_dir", return_value=self.target),
                patch.object(install, "_copies", return_value=[self.target]),
                patch.object(install, "_drop_mod_index"),
                patch.object(install, "sync_player_mods", return_value=False),
                patch.object(rival_mods, "own_subscribed", return_value=self.item)):
            patcher.start()
            self.addCleanup(patcher.stop)

    def version_eight(self):
        # The public build has the original seven files and the lineup picker.
        payload = rivals.own_ai()
        for later in ("CivvisVotesXP2.sql", "CivvisAdjacencies.sql"):
            payload.pop(later)
            payload[rivals.MANIFEST] = payload[rivals.MANIFEST].replace(f"    <File>{later}</File>\n", "")
        payload["CivvisSetup.sql"] = "-- lineup only"
        for name, text in payload.items():
            (self.item / name).write_text(text, encoding="utf-8")
        return payload

    def test_only_the_known_old_build_gets_the_missing_files_in_control(self):
        old = self.version_eight()
        with patch.object(rivals, "build_id", return_value="a9829bfa8524") as identify:
            install.install(self.config)
        identify.assert_called_once_with(old)
        self.assertEqual(old, {f.name: f.read_text(encoding="utf-8") for f in self.item.iterdir()})
        self.assertFalse((self.root / rival_mods.installed_folder(rival_mods.OWN_NAME)).exists())
        manifest = ET.parse(self.target / "CivvisControl.modinfo")
        for name, text in rivals.bonuses().items():
            contents = (self.target / name).read_text(encoding="utf-8")
            if name == "CivvisBonuses.sql":
                self.assertTrue(contents.startswith(text))
                with contextlib.closing(sqlite3.connect(":memory:")) as db:
                    db.execute("CREATE TABLE GlobalParameters(Name PRIMARY KEY, Value)")
                    db.executescript(contents[len(text):])
                    self.assertEqual(db.execute("SELECT * FROM GlobalParameters").fetchall(),
                                     [("CIVVIS_CONTROL_BONUSES", "1")])
            else:
                self.assertEqual(contents, text)
            self.assertEqual([f.text for f in manifest.findall("Files/File")].count(name), 1)
            self.assertEqual([f.text for f in manifest.findall("InGameActions/*/File")].count(name), 1)
        self.assertEqual(len(manifest.findall("ActionCriteria/Criteria")), 2)
        with contextlib.closing(sqlite3.connect(":memory:")) as db:
            db.executescript("""
                CREATE TABLE DomainValues(Domain, Value, Name);
                CREATE TABLE Parameters(ParameterId, Name, Domain, DefaultValue,
                    ConfigurationGroup, ConfigurationId, GroupId, Visible);
                INSERT INTO Parameters (ConfigurationGroup, ConfigurationId, DefaultValue)
                    VALUES ('Game', 'CIVVIS_LINEUP', 'mixed'), ('Game', 'GAME_HANDICAP', 'DIFFICULTY_DEITY');
            """)
            db.executescript((self.target / "CivvisBenchBonuses.sql").read_text())
            self.assertEqual(dict(db.execute("SELECT ConfigurationId, DefaultValue FROM Parameters")),
                             {"CIVVIS_LINEUP": "split", "GAME_HANDICAP": "DIFFICULTY_DEITY",
                              "CIVVIS_BONUSES": "ai1"})
        # A following game on the old item without an override loads no bonus script.
        install.install({**self.config, "AiFixBonuses": None})
        self.assertNotIn("CivvisBonuses", (self.target / "CivvisControl.modinfo").read_text())

    def test_current_and_broken_subscriptions_are_distinguished_before_install(self):
        self.version_eight()
        with self.assertRaisesRegex(SystemExit, "no CIVVIS bonuses picker"):
            install.install(self.config)
        self.assertFalse(self.target.exists())
        for name, text in rivals.files().items():
            (self.item / name).write_text(text, encoding="utf-8")
        for key in rivals.BONUS_LEVELS:
            self.assertFalse(install._needs_bonus_files(self.item, key))
        install.install({**self.config, "AiFixLegacyBonuses": True})
        self.assertFalse((self.target / "CivvisBonuses.lua").exists())
        self.assertNotIn("CivvisBonusOpening", (self.target / "CivvisControl.modinfo").read_text())
        self.assertIn("DefaultValue = 'ai1'", (self.target / "CivvisBenchBonuses.sql").read_text())
        path = self.item / rivals.MANIFEST
        original = path.read_text(encoding="utf-8")
        for changed in (original.replace("<Value>ai1</Value>", "<Value>ai8</Value>"),
                        original.replace(rivals.BONUS_ACTIONS, 2 * rivals.BONUS_ACTIONS),
                        original.replace("<File>CivvisOpening.sql</File>", "")):
            path.write_text(changed, encoding="utf-8")
            with self.assertRaisesRegex(SystemExit, "Finish updating"):
                install.install(self.config)
        path.write_text(original, encoding="utf-8")
        (self.item / "CivvisOpening.sql").unlink()
        self.assertFalse(install._needs_bonus_files(self.item, "lv9"))
        with self.assertRaisesRegex(SystemExit, "CivvisOpening.sql"):
            install.install(self.config)
        (self.item / "CivvisBonuses.lua").write_text("")
        with self.assertRaisesRegex(SystemExit, "CivvisBonuses.lua"):
            install.install(self.config)
        (self.item / rivals.MANIFEST).write_text("<Mod")
        with self.assertRaisesRegex(SystemExit, "Finish updating"):
            install.install(self.config)

    def test_local_install_is_used_once_and_two_copies_leave_both_alone(self):
        write_files(self.item, rivals.files())
        temporary = self.root / rival_mods.installed_folder(rival_mods.OWN_NAME)
        with patch.object(rival_mods, "own_subscribed", return_value=None):
            install.install(self.config)
            self.assertFalse(temporary.exists())
            install.install({**self.config, "AiFixBonuses": {}})
            self.assertFalse(temporary.exists(), "a default game must also use the manual install")
            temporary.mkdir()
            (temporary / rivals.MANIFEST).write_text("<Mod/>")
            install.install(self.config)
            self.assertFalse(temporary.exists())
        local = write_files(self.root / "local", {rivals.MANIFEST: "<Mod/>"})
        with self.assertRaisesRegex(SystemExit, "Multiple CIVVIS AI fix copies"):
            install.install(self.config)
        self.assertTrue((self.item / rivals.MANIFEST).is_file())
        self.assertTrue((local / rivals.MANIFEST).is_file())


class PlayTest(unittest.TestCase):
    RS = rival_mods.REGISTRY["real-strategy"].mod_id

    @staticmethod
    def args(**changes):
        values = dict(difficulty="DIFFICULTY_DEITY", map_size="MAPSIZE_SMALL",
                      speed="GAMESPEED_ONLINE", map="Continents.lua", leader="LEADER_TRAJAN",
                      game_mode=[], ruleset="RULESET_EXPANSION_2")
        values.update(changes)
        return SimpleNamespace(**values)

    def test_the_game_must_report_the_requested_opponent(self) -> None:
        stock, modded = self.args(), self.args(rival_mods=["real-strategy"])
        self.assertEqual(civ6_play.rival_mods_drift({"rival_mods": []}, stock), [])
        self.assertEqual(civ6_play.rival_mods_drift({"rival_mods": [self.RS]}, modded), [])
        self.assertEqual(civ6_play.rival_mods_drift({"rival_mods": [self.RS.lower()]}, modded), [])
        self.assertTrue(civ6_play.rival_mods_drift({"rival_mods": []}, modded),
                        "a game filed under Real Strategy that did not load it")
        self.assertTrue(civ6_play.rival_mods_drift({"rival_mods": [self.RS]}, stock),
                        "a stock-AI game with Real Strategy left on")

    def test_our_own_mod_plays_every_computer_seat_and_never_ours(self) -> None:
        own = self.args(rival_mods=[rival_mods.OWN_NAME])
        self.assertEqual(civ6_play.own_mod_seats(own), "1,2,3,4,5")
        own.players = 4
        self.assertEqual(civ6_play.own_mod_seats(own), "1,2,3")
        self.assertEqual(civ6_play.own_mod_seats(self.args()), "", "out of every other game")
        self.assertEqual(civ6_play.own_mod_seats(self.args(rival_mods=["real-strategy"])), "")
        self.assertEqual(civ6_play.rival_mods_drift({"rival_mods": [rival_mods.OWN_MOD_ID]}, own), [])
        self.assertTrue(civ6_play.rival_mods_drift({"rival_mods": []}, own),
                        "a game filed against our mod that did not load it")

    def test_the_command_line_reaches_the_control_mod(self) -> None:
        parsed = civ6_play.build_parser().parse_args(["--rival-mods", rival_mods.OWN_NAME])
        parsed.rival_mods = rival_mods.parse_opponents(parsed.rival_mods)
        config = civ6_play.build_config(parsed)
        self.assertEqual((config["RivalMods"], config["AiFixSeats"]), ([rival_mods.OWN_NAME], "1,2,3,4,5"))
        self.assertNotIn("AiFixTrial", config)
        parsed.rival_mods = rival_mods.parse_opponents(rival_mods.TRIAL_NAME)
        config = civ6_play.build_config(parsed)
        self.assertEqual((config["RivalMods"], config["AiFixSeats"], config["AiFixTrial"]),
                         ([rival_mods.TRIAL_NAME], "1,2,3,4,5", True))
        self.assertEqual(civ6_play.rival_mods_drift({"rival_mods": [rival_mods.TRIAL_MOD_ID]}, parsed), [])
        self.assertTrue(civ6_play.rival_mods_drift({"rival_mods": [rival_mods.OWN_MOD_ID]}, parsed),
                        "the published build is not the trial build")

    def test_an_older_mod_that_reports_nothing_is_unverified_not_wrong(self) -> None:
        modded = self.args(rival_mods=["real-strategy"])
        self.assertEqual(civ6_play.rival_mods_drift({}, modded), [])
        self.assertEqual(civ6_play.rival_mods_drift({"rival_mods": "?"}, modded), [])

    def test_a_wrong_opponent_is_not_a_configured_game(self) -> None:
        event = {"difficulty": "DIFFICULTY_DEITY", "size": "MAPSIZE_SMALL",
                 "speed": "GAMESPEED_ONLINE", "map": "Continents.lua",
                 "leader": "LEADER_TRAJAN", "modes": [], "ruleset": "RULESET_EXPANSION_2",
                 "rival_mods": []}
        self.assertTrue(civ6_play.seat_matches_requested(event, self.args())[0])
        self.assertFalse(civ6_play.seat_matches_requested(
            event, self.args(rival_mods=["real-strategy"]))[0])

    def test_the_config_names_the_request_and_every_known_id(self) -> None:
        class Defaults(SimpleNamespace):
            def __getattr__(self, name):
                return None

        base = dict(tag="t", game_mode=[], difficulty="DIFFICULTY_DEITY",
                    map_size="MAPSIZE_SMALL", speed="GAMESPEED_ONLINE",
                    map="Continents.lua", leader="LEADER_TRAJAN")
        stock = civ6_play.build_config(Defaults(**base))
        self.assertEqual(stock["RivalMods"], [])
        self.assertIn(self.RS, stock["RivalModIds"])
        modded = civ6_play.build_config(Defaults(**base, rival_mods=["real-strategy"]))
        self.assertEqual(modded["RivalMods"], ["real-strategy"])

    def test_an_unknown_name_is_refused_at_the_command_line(self) -> None:
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            civ6_play.main(["--rival-mods", "smarter-ai", "--status"])


class RecordTest(unittest.TestCase):
    """The opponent reaches the run's summary and its ledger row."""

    def test_a_summary_carries_the_request_and_the_games_answer(self) -> None:
        """The first live T12 game, civvis-t12-20261206T030650Z, wrote `rival_mods_active:
        None` because only the attached run's summary read the seat's answer."""
        args = civ6_play.build_parser().parse_args(["--tag", "civvis-t12-x"])
        args.rival_mods = ["real-strategy"]  # as `main` leaves it
        with tempfile.TemporaryDirectory() as directory, contextlib.redirect_stdout(io.StringIO()):
            summary = civ6_play.run_summary(args, civ6_play.build_config(args),
                                            {"rival_mods": ["real-strategy"]}, Path(directory), "stopped")
        self.assertEqual((summary["rival_mods"], summary["rival_mods_active"]),
                         (["real-strategy"], ["real-strategy"]))
    def test_a_modded_row_names_its_opponent_and_a_stock_row_is_unchanged(self) -> None:
        import civ6_ladder
        stock = {"tag": "civvis-t11-x", "last_turn": 250}
        modded = {**stock, "tag": "civvis-t12-x", "rival_mods": ["real-strategy"]}
        for build in (civ6_ladder.entry_from, civ6_ladder.result_entry):
            with self.subTest(build=build.__name__):
                self.assertNotIn("rival_mods", build(stock))
                self.assertNotIn("rival_mods", build({**stock, "rival_mods": []}))
                self.assertEqual(build(modded)["rival_mods"], ["real-strategy"])


class ClimbTest(unittest.TestCase):
    def seat(self, text):
        with tempfile.TemporaryDirectory() as temporary:
            policy = Path(temporary) / "policy"
            policy.write_text(text)
            args = SimpleNamespace(leader=None, difficulty="DIFFICULTY_PRINCE", victory="science",
                                   map="Continents.lua", map_size="MAPSIZE_SMALL", rival_mods=[])
            warnings = []
            applied = climb.operator_seat(args, path=policy, warn=warnings.append)
            return args, applied, warnings

    def test_the_policy_key_names_the_rivals_mods_per_game(self) -> None:
        args, applied, warnings = self.seat("CIVVIS_SEAT_RIVAL_MODS=real-strategy\n")
        self.assertEqual((args.rival_mods, applied["rival_mods"]), (["real-strategy"], ["real-strategy"]))
        args, applied, _ = self.seat("CIVVIS_SEAT_RIVAL_MODS=\n")
        self.assertEqual((args.rival_mods, applied.get("rival_mods")), ([], []))
        args, applied, _ = self.seat("CIVVIS_SEAT_MAP=Continents.lua\n")
        self.assertNotIn("rival_mods", applied)

    def test_an_unknown_name_keeps_the_opponent_with_a_warning(self) -> None:
        args, applied, warnings = self.seat("CIVVIS_SEAT_RIVAL_MODS=real-stratgey\n")
        self.assertEqual(args.rival_mods, [])
        self.assertNotIn("rival_mods", applied)
        self.assertTrue(any("real-stratgey" in warning for warning in warnings))

    def test_the_play_command_carries_it_only_when_set(self) -> None:
        def command(**changes):
            values = dict(
                difficulty="DIFFICULTY_DEITY", map="Continents.lua", map_size="MAPSIZE_SMALL",
                speed="GAMESPEED_ONLINE", leader=None, max_turns=250, timeout=7200.0,
                timeout_ceiling=None, probe_citizens=False, campus_specialist=False,
                envoys=False, envoy_place=False, envoy_level=False, envoy_levy=False,
                envoy_consider=False, victory="science", strategy="auto",
                war_from_plan=False, tile_export_every=25, refresh_seconds=None,
                no_peace_deterrence=False, with_=[], without=[],
                no_counter_resolutions=False, combat_frames=0, replan_frames=2,
                settler_escort_cap_sync=True, restart_below_leader_ratio=None)
            values.update(changes)
            return climb.play_command(SimpleNamespace(**values), "t",
                                      Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--rival-mods", command())
        self.assertNotIn("--rival-mods", command(rival_mods=[]))
        modded = command(rival_mods=["real-strategy"])
        self.assertEqual(modded[modded.index("--rival-mods") + 1], "real-strategy")

    def test_a_modded_opponent_gets_its_own_difficulty_schedule(self) -> None:
        args, _, _ = self.seat(
            "CIVVIS_SEAT_DIFFICULTY_SCHEDULE=blocks\n"
            "CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_DEITY:1\n"
            "CIVVIS_SEAT_RIVAL_MODS=real-strategy\n")
        args.load_save, args.max_turns, args.speed = None, 250, "GAMESPEED_ONLINE"
        with tempfile.TemporaryDirectory() as temporary:
            schedule = climb.difficulty_blocks_for(args, Path(temporary), "civvis-t12-", [])
            self.assertEqual(schedule.seat["rival_mods"], ["real-strategy"])
            args.rival_mods = []
            stock = climb.difficulty_blocks_for(args, Path(temporary), "civvis-t12-", [])
            self.assertNotIn("rival_mods", stock.seat)


if __name__ == "__main__":
    unittest.main()
